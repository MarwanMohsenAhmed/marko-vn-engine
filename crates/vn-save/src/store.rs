//! Atomic, crash-safe directory save store with backup, monotonic generations,
//! lightweight metadata listing/deletion, and cross-instance lock serialization.
//!
//! # On-Disk Layout
//! - Run slot `n`: `slot-<n>.sav` (primary) and `slot-<n>.sav.bak` (backup)
//! - Profile: `profile.sav` (primary) and `profile.sav.bak` (backup)
//! - Temporary write files (same directory): `.<filename>.tmp.<pid>.<seq>`
//!
//! # Cross-Instance Lock Registry
//! Every [`SaveStore`] opened against the same canonical directory shares a single
//! in-process `Arc<Mutex<()>>` via a process-wide weak lock registry, so independent
//! `SaveStore::open(dir)` instances serialize concurrent saves, loads, listings, and
//! deletions cleanly without leaking memory once stores are dropped.
//!
//! # Platform Durability Semantics
//! - **Unix / Android (`#[cfg(unix)]`)**: Each write calls `File::sync_all` on
//!   the temp file before renaming, then opens the save directory and calls
//!   `File::sync_all` so rename directory entries are durable on POSIX/ext4/F2FS.
//! - **Windows (`#[cfg(not(unix))]`)**: Each write calls `File::sync_all` on
//!   the temp file before renaming via `std::fs::rename` (`MoveFileExW` with
//!   `MOVEFILE_REPLACE_EXISTING`). Windows does not permit opening a directory
//!   handle with `std::fs::File::open` for `FlushFileBuffers` without
//!   `FILE_FLAG_BACKUP_SEMANTICS` and elevated privileges, so directory metadata
//!   flushing is **not** performed on Windows; the OS NTFS journal orders file
//!   renames, but power-loss durability of the directory entry update is not
//!   synchronously forced by this crate on Windows.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use vn_core::Interner;
use vn_state::{GameState, PersistentProfile};
use vn_story::StorySnapshot;

use crate::codec::{
    deserialize_profile_with_migrations, deserialize_run_with_migrations, serialize_profile,
    serialize_run, serialize_run_with_backlog, ParsedSave, RunSaveData, SavedBacklogEntry,
};
use crate::envelope::{
    parse_envelope, parse_envelope_header, SaveKind, CURRENT_FORMAT_VERSION, MAX_SAVE_BYTES,
};
use crate::error::{Result, SaveError, SlotTarget};
use crate::migrate::MigrationChain;

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

type LockRegistry = Mutex<BTreeMap<PathBuf, Weak<Mutex<()>>>>;

static STORE_LOCK_REGISTRY: OnceLock<LockRegistry> = OnceLock::new();

fn acquire_directory_lock(root: &Path) -> Arc<Mutex<()>> {
    let key = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let registry = STORE_LOCK_REGISTRY.get_or_init(|| Mutex::new(BTreeMap::new()));
    let mut map = registry
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map.retain(|_, weak| weak.strong_count() > 0);
    if let Some(existing) = map.get(&key).and_then(Weak::upgrade) {
        return existing;
    }
    let lock = Arc::new(Mutex::new(()));
    map.insert(key, Arc::downgrade(&lock));
    lock
}

/// Indicates whether a loaded save came from the primary file or the backup file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LoadSource {
    /// Loaded from the primary save file (`slot-<n>.sav` or `profile.sav`).
    Primary,
    /// Loaded from the backup save file (`slot-<n>.sav.bak` or `profile.sav.bak`).
    Backup,
}

/// Result of loading a save from [`SaveStore`], including provenance and fallback status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadOutcome<T> {
    /// Validated domain data restored from the winning file.
    pub data: T,
    /// Which file (`Primary` or `Backup`) was selected.
    pub source: LoadSource,
    /// Monotonic generation of the selected save.
    pub generation: u64,
    /// `true` when the primary file was missing, corrupt, or older than the backup.
    ///
    /// Callers should surface fallback visibly rather than silently resurrecting older state.
    pub fell_back: bool,
    /// Original on-disk format version before any migrations ran.
    pub source_version: u32,
}

/// Lightweight metadata for a run save slot discovered without full payload deserialization.
///
/// Extracted solely from the save envelope header and FNV-1a 64-bit payload checksum
/// (no JSON parsing, no `Interner` remapping, and no `GameState` reconstruction).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SaveMeta {
    /// Run slot number (`slot-<slot>.sav`).
    pub slot: u32,
    /// Format version recorded in the winning file's envelope header.
    pub version: u32,
    /// Monotonic generation recorded in the winning file's envelope header.
    pub generation: u64,
    /// Which file (`Primary` or `Backup`) supplied this metadata.
    pub source: LoadSource,
    /// `true` when the primary file was missing, corrupt, or older than the backup.
    pub fell_back: bool,
    /// File size in bytes of the winning file.
    pub size_bytes: u64,
}

/// Directory-backed atomic save store for run slots and the persistent profile.
#[derive(Debug, Clone)]
pub struct SaveStore {
    root: PathBuf,
    migrations: MigrationChain,
    lock: Arc<Mutex<()>>,
}

impl SaveStore {
    /// Opens (creating if absent) a save store rooted at `root` using [`MigrationChain::standard`].
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        Self::with_migrations(root, MigrationChain::standard())
    }

    /// Opens (creating if absent) a save store rooted at `root` using a custom [`MigrationChain`].
    pub fn with_migrations(root: impl Into<PathBuf>, migrations: MigrationChain) -> Result<Self> {
        let root = root.into();
        if !root.exists() {
            fs::create_dir_all(&root).map_err(|source| SaveError::Io {
                path: root.clone(),
                operation: "create_dir_all",
                source,
            })?;
        } else if !root.is_dir() {
            return Err(SaveError::Io {
                path: root,
                operation: "open_store",
                source: std::io::Error::new(
                    ErrorKind::InvalidInput,
                    "save store root path is not a directory",
                ),
            });
        }
        let lock = acquire_directory_lock(&root);
        Ok(Self {
            root,
            migrations,
            lock,
        })
    }

    /// Returns the root directory of this save store.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the primary file path for run `slot` (`slot-<slot>.sav`).
    #[must_use]
    pub fn slot_path(&self, slot: u32) -> PathBuf {
        self.root.join(format!("slot-{slot}.sav"))
    }

    /// Returns the backup file path for run `slot` (`slot-<slot>.sav.bak`).
    #[must_use]
    pub fn slot_backup_path(&self, slot: u32) -> PathBuf {
        self.root.join(format!("slot-{slot}.sav.bak"))
    }

    /// Returns the primary file path for the persistent profile (`profile.sav`).
    #[must_use]
    pub fn profile_path(&self) -> PathBuf {
        self.root.join("profile.sav")
    }

    /// Returns the backup file path for the persistent profile (`profile.sav.bak`).
    #[must_use]
    pub fn profile_backup_path(&self) -> PathBuf {
        self.root.join("profile.sav.bak")
    }

    /// Returns `true` if either the primary or backup profile file currently exists on disk.
    #[must_use]
    pub fn has_profile(&self) -> bool {
        let _guard = self.lock_store();
        self.profile_path().exists() || self.profile_backup_path().exists()
    }

    /// Lists lightweight [`SaveMeta`] for all valid run slots in ascending slot order
    /// without performing full JSON deserialization.
    ///
    /// For each discovered slot, both primary (`slot-<n>.sav`) and backup
    /// (`slot-<n>.sav.bak`) are checked by envelope header + FNV-1a checksum + supported
    /// version. If a primary file is missing, corrupt, or older than its valid backup,
    /// the backup is reported with `source: LoadSource::Backup` and `fell_back: true`.
    /// Slots where neither primary nor backup has a valid envelope are skipped so a
    /// single corrupt slot cannot break directory listing.
    pub fn list_slots(&self) -> Result<Vec<SaveMeta>> {
        let _guard = self.lock_store();
        let mut discovered = BTreeSet::new();
        let entries = fs::read_dir(&self.root).map_err(|source| SaveError::Io {
            path: self.root.clone(),
            operation: "read_dir",
            source,
        })?;
        for entry in entries {
            let entry = entry.map_err(|source| SaveError::Io {
                path: self.root.clone(),
                operation: "read_dir_entry",
                source,
            })?;
            if let Some(name) = entry.file_name().to_str() {
                if let Some(slot) = parse_slot_filename(name) {
                    discovered.insert(slot);
                }
            }
        }

        let mut metas = Vec::with_capacity(discovered.len());
        for slot in discovered {
            if let Ok(meta) = self.inspect_slot_meta_unlocked(slot) {
                metas.push(meta);
            }
        }
        Ok(metas)
    }

    /// Inspects lightweight [`SaveMeta`] for a single run `slot` without performing
    /// full JSON deserialization.
    ///
    /// Returns [`SaveError::NotFound`] if neither primary nor backup exists,
    /// [`SaveError::BothSlotsCorrupt`] if both exist and fail envelope validation,
    /// or the single file's error if only one exists and fails envelope validation.
    pub fn slot_meta(&self, slot: u32) -> Result<SaveMeta> {
        let _guard = self.lock_store();
        self.inspect_slot_meta_unlocked(slot)
    }

    /// Deletes both primary and backup files for run `slot` without deserializing them.
    ///
    /// Returns `Ok(true)` if at least one file existed and was removed, or `Ok(false)`
    /// if the slot was already absent.
    pub fn delete_slot(&self, slot: u32) -> Result<bool> {
        let _guard = self.lock_store();
        let primary = self.slot_path(slot);
        let backup = self.slot_backup_path(slot);
        self.delete_pair_unlocked(&primary, &backup)
    }

    /// Deletes both primary and backup profile files without deserializing them.
    ///
    /// Returns `Ok(true)` if at least one file existed and was removed, or `Ok(false)`
    /// if no profile files existed.
    pub fn delete_profile(&self) -> Result<bool> {
        let _guard = self.lock_store();
        let primary = self.profile_path();
        let backup = self.profile_backup_path();
        self.delete_pair_unlocked(&primary, &backup)
    }

    /// Computes the next monotonic generation (`max(valid existing) + 1`, or `1` if none)
    /// for run `slot`.
    ///
    /// Refuses with [`SaveError::UnsupportedVersion`] if the primary file carries a future
    /// format version.
    pub fn next_run_generation(&self, slot: u32) -> Result<u64> {
        let _guard = self.lock_store();
        let target = SlotTarget::Run(slot);
        let inspection = self.inspect_existing(
            SaveKind::Run,
            &self.slot_path(slot),
            &self.slot_backup_path(slot),
        )?;
        next_gen_from_inspection(target, &inspection)
    }

    /// Computes the next monotonic generation (`max(valid existing) + 1`, or `1` if none)
    /// for the persistent profile.
    ///
    /// Refuses with [`SaveError::UnsupportedVersion`] if the primary file carries a future
    /// format version.
    pub fn next_profile_generation(&self) -> Result<u64> {
        let _guard = self.lock_store();
        let target = SlotTarget::Profile;
        let inspection = self.inspect_existing(
            SaveKind::Profile,
            &self.profile_path(),
            &self.profile_backup_path(),
        )?;
        next_gen_from_inspection(target, &inspection)
    }

    /// Atomically saves a run (`GameState` + `StorySnapshot`) to `slot` with explicit `generation`.
    ///
    /// Rejects `generation <= newest_valid_existing_generation` with
    /// [`SaveError::GenerationRegression`].
    pub fn save_run(
        &self,
        slot: u32,
        generation: u64,
        state: &GameState,
        story: &StorySnapshot,
        interner: &Interner,
    ) -> Result<()> {
        let bytes = serialize_run(generation, state, story, interner)?;
        let primary = self.slot_path(slot);
        let backup = self.slot_backup_path(slot);
        self.atomic_save(
            SlotTarget::Run(slot),
            SaveKind::Run,
            generation,
            &primary,
            &backup,
            &bytes,
        )
    }

    /// Atomically saves a run (`GameState` + `StorySnapshot` + dialogue backlog) to `slot`
    /// with explicit `generation`.
    ///
    /// Rejects `generation <= newest_valid_existing_generation` with
    /// [`SaveError::GenerationRegression`].
    pub fn save_run_with_backlog(
        &self,
        slot: u32,
        generation: u64,
        state: &GameState,
        story: &StorySnapshot,
        backlog: &[SavedBacklogEntry],
        interner: &Interner,
    ) -> Result<()> {
        let bytes = serialize_run_with_backlog(generation, state, story, backlog, interner)?;
        let primary = self.slot_path(slot);
        let backup = self.slot_backup_path(slot);
        self.atomic_save(
            SlotTarget::Run(slot),
            SaveKind::Run,
            generation,
            &primary,
            &backup,
            &bytes,
        )
    }

    /// Atomically saves the persistent player profile with explicit `generation`.
    ///
    /// Rejects `generation <= newest_valid_existing_generation` with
    /// [`SaveError::GenerationRegression`].
    pub fn save_profile(
        &self,
        generation: u64,
        profile: &PersistentProfile,
        interner: &Interner,
    ) -> Result<()> {
        let bytes = serialize_profile(generation, profile, interner)?;
        let primary = self.profile_path();
        let backup = self.profile_backup_path();
        self.atomic_save(
            SlotTarget::Profile,
            SaveKind::Profile,
            generation,
            &primary,
            &backup,
            &bytes,
        )
    }

    /// Loads run `slot`, validating both primary and backup when present and selecting
    /// the newest valid generation.
    ///
    /// Names are interned through a trial `Interner` and committed to `interner` only
    /// after the winning file passes full validation. Restoring a [`vn_story::StoryMachine`]
    /// and verifying `StorySnapshot` against the active [`vn_story::Program`] remains
    /// `vn-story`'s responsibility.
    pub fn load_run(&self, slot: u32, interner: &mut Interner) -> Result<LoadOutcome<RunSaveData>> {
        let primary_path = self.slot_path(slot);
        let backup_path = self.slot_backup_path(slot);
        self.load_pair(
            SlotTarget::Run(slot),
            &primary_path,
            &backup_path,
            interner,
            deserialize_run_with_migrations,
        )
    }

    /// Loads the persistent player profile, validating both primary and backup when
    /// present and selecting the newest valid generation.
    pub fn load_profile(&self, interner: &mut Interner) -> Result<LoadOutcome<PersistentProfile>> {
        let primary_path = self.profile_path();
        let backup_path = self.profile_backup_path();
        self.load_pair(
            SlotTarget::Profile,
            &primary_path,
            &backup_path,
            interner,
            deserialize_profile_with_migrations,
        )
    }

    fn lock_store(&self) -> MutexGuard<'_, ()> {
        self.lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn inspect_slot_meta_unlocked(&self, slot: u32) -> Result<SaveMeta> {
        let primary = probe_meta(&self.slot_path(slot), SaveKind::Run, &self.migrations);
        let backup = probe_meta(
            &self.slot_backup_path(slot),
            SaveKind::Run,
            &self.migrations,
        );
        let target = SlotTarget::Run(slot);

        match (primary, backup) {
            (MetaProbe::Missing, MetaProbe::Missing) => Err(SaveError::NotFound { target }),
            (
                MetaProbe::Valid {
                    version,
                    generation,
                    size_bytes,
                },
                MetaProbe::Missing | MetaProbe::Corrupt(_),
            ) => Ok(SaveMeta {
                slot,
                version,
                generation,
                source: LoadSource::Primary,
                fell_back: false,
                size_bytes,
            }),
            (
                MetaProbe::Missing | MetaProbe::Corrupt(_),
                MetaProbe::Valid {
                    version,
                    generation,
                    size_bytes,
                },
            ) => Ok(SaveMeta {
                slot,
                version,
                generation,
                source: LoadSource::Backup,
                fell_back: true,
                size_bytes,
            }),
            (
                MetaProbe::Valid {
                    version: p_ver,
                    generation: p_gen,
                    size_bytes: p_size,
                },
                MetaProbe::Valid {
                    version: b_ver,
                    generation: b_gen,
                    size_bytes: b_size,
                },
            ) => {
                if p_gen >= b_gen {
                    Ok(SaveMeta {
                        slot,
                        version: p_ver,
                        generation: p_gen,
                        source: LoadSource::Primary,
                        fell_back: false,
                        size_bytes: p_size,
                    })
                } else {
                    Ok(SaveMeta {
                        slot,
                        version: b_ver,
                        generation: b_gen,
                        source: LoadSource::Backup,
                        fell_back: true,
                        size_bytes: b_size,
                    })
                }
            }
            (MetaProbe::Corrupt(err), MetaProbe::Missing)
            | (MetaProbe::Missing, MetaProbe::Corrupt(err)) => Err(err),
            (MetaProbe::Corrupt(primary_err), MetaProbe::Corrupt(backup_err)) => {
                Err(SaveError::BothSlotsCorrupt {
                    target,
                    primary: Box::new(primary_err),
                    backup: Box::new(backup_err),
                })
            }
        }
    }

    fn delete_pair_unlocked(&self, primary: &Path, backup: &Path) -> Result<bool> {
        let mut removed = false;
        for path in [primary, backup] {
            match fs::remove_file(path) {
                Ok(()) => removed = true,
                Err(err) if err.kind() == ErrorKind::NotFound => {}
                Err(source) => {
                    return Err(SaveError::Io {
                        path: path.to_path_buf(),
                        operation: "remove_file",
                        source,
                    });
                }
            }
        }
        if removed {
            sync_directory(&self.root)?;
        }
        Ok(removed)
    }

    fn atomic_save(
        &self,
        target: SlotTarget,
        kind: SaveKind,
        generation: u64,
        primary_path: &Path,
        backup_path: &Path,
        bytes: &[u8],
    ) -> Result<()> {
        let _store_guard = self.lock_store();

        // Step 1: Inspect existing files and enforce downgrade/generation protection before
        // writing anything to disk.
        let existing = self.inspect_existing(kind, primary_path, backup_path)?;

        if let FileClassification::FutureVersion { version, .. } = existing.primary {
            return Err(SaveError::UnsupportedVersion {
                version,
                current: CURRENT_FORMAT_VERSION,
            });
        }
        if let FileClassification::Corrupt {
            header_generation: Some(hdr_gen),
        } = existing.primary
        {
            if generation <= hdr_gen {
                return Err(SaveError::GenerationRegression {
                    target,
                    provided: generation,
                    existing: hdr_gen,
                });
            }
        }
        if let Some(newest) = existing.max_valid_gen {
            if generation <= newest {
                return Err(SaveError::GenerationRegression {
                    target,
                    provided: generation,
                    existing: newest,
                });
            }
        }

        // Step 2: Create a unique temp file in the same directory, write all bytes, sync_all.
        let (temp_path, mut temp_file) = create_unique_temp_file(&self.root, primary_path)?;
        let mut guard = TempFileGuard::new(temp_path.clone());

        temp_file.write_all(bytes).map_err(|source| SaveError::Io {
            path: temp_path.clone(),
            operation: "write",
            source,
        })?;
        temp_file.sync_all().map_err(|source| SaveError::Io {
            path: temp_path.clone(),
            operation: "sync_all",
            source,
        })?;
        // Explicitly close handle before rename (required on Windows, clean on Unix).
        drop(temp_file);

        // Step 3: Rotate primary -> .bak ONLY if primary is valid and either backup is
        // missing/corrupt or primary's generation is strictly greater than backup's generation.
        // Never overwrite a backup whose generation >= primary, never overwrite a future-version
        // backup, and never rotate a corrupt primary over a backup.
        let should_rotate = match (&existing.primary, &existing.backup) {
            (
                FileClassification::Valid { .. },
                FileClassification::Missing | FileClassification::Corrupt { .. },
            ) => true,
            (
                FileClassification::Valid { generation: p_gen },
                FileClassification::Valid { generation: b_gen },
            ) => p_gen > b_gen,
            _ => false,
        };
        if should_rotate && primary_path.exists() {
            fs::rename(primary_path, backup_path).map_err(|source| SaveError::Io {
                path: primary_path.to_path_buf(),
                operation: "rename_primary_to_backup",
                source,
            })?;
        }

        // Step 4: Atomically promote temp -> primary.
        fs::rename(&temp_path, primary_path).map_err(|source| SaveError::Io {
            path: temp_path.clone(),
            operation: "rename_temp_to_primary",
            source,
        })?;
        guard.disarm();

        // Step 5: Sync parent directory where the platform supports it.
        sync_directory(&self.root)?;
        Ok(())
    }

    fn inspect_existing(
        &self,
        kind: SaveKind,
        primary_path: &Path,
        backup_path: &Path,
    ) -> Result<SlotInspection> {
        let primary = self.classify_file(kind, primary_path)?;
        let backup = self.classify_file(kind, backup_path)?;
        let max_valid_gen = match (&primary, &backup) {
            (
                FileClassification::Valid { generation: a },
                FileClassification::Valid { generation: b },
            ) => Some((*a).max(*b)),
            (FileClassification::Valid { generation: a }, _) => Some(*a),
            (_, FileClassification::Valid { generation: b }) => Some(*b),
            _ => None,
        };
        Ok(SlotInspection {
            primary,
            backup,
            max_valid_gen,
        })
    }

    fn classify_file(&self, kind: SaveKind, path: &Path) -> Result<FileClassification> {
        let bytes = match read_file_bounded(path) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(FileClassification::Missing),
            Err(SaveError::InputTooLarge { .. }) => {
                return Ok(FileClassification::Corrupt {
                    header_generation: None,
                });
            }
            Err(err) => return Err(err),
        };

        let header = parse_envelope_header(&bytes).ok();
        if let Some(hdr) = header {
            if hdr.version > CURRENT_FORMAT_VERSION {
                return Ok(FileClassification::FutureVersion {
                    version: hdr.version,
                });
            }
        }

        let mut scratch = Interner::new();
        let res = match kind {
            SaveKind::Run => {
                deserialize_run_with_migrations(&bytes, &mut scratch, &self.migrations)
                    .map(|p| p.generation)
            }
            SaveKind::Profile => {
                deserialize_profile_with_migrations(&bytes, &mut scratch, &self.migrations)
                    .map(|p| p.generation)
            }
        };
        match res {
            Ok(generation) => Ok(FileClassification::Valid { generation }),
            Err(_) => Ok(FileClassification::Corrupt {
                header_generation: header.filter(|h| h.kind == kind).map(|h| h.generation),
            }),
        }
    }

    fn load_pair<T, F>(
        &self,
        target: SlotTarget,
        primary_path: &Path,
        backup_path: &Path,
        interner: &mut Interner,
        decode: F,
    ) -> Result<LoadOutcome<T>>
    where
        F: Fn(&[u8], &mut Interner, &MigrationChain) -> Result<ParsedSave<T>>,
    {
        let _store_guard = self.lock_store();
        let primary_state = probe_file(primary_path, &self.migrations, &decode);
        let backup_state = probe_file(backup_path, &self.migrations, &decode);

        match (primary_state, backup_state) {
            (FileProbe::Missing, FileProbe::Missing) => Err(SaveError::NotFound { target }),
            (FileProbe::Valid { bytes, .. }, FileProbe::Missing | FileProbe::Corrupt(_)) => {
                let parsed = decode(&bytes, interner, &self.migrations)?;
                Ok(LoadOutcome {
                    data: parsed.data,
                    source: LoadSource::Primary,
                    generation: parsed.generation,
                    fell_back: false,
                    source_version: parsed.source_version,
                })
            }
            (FileProbe::Missing | FileProbe::Corrupt(_), FileProbe::Valid { bytes, .. }) => {
                let parsed = decode(&bytes, interner, &self.migrations)?;
                Ok(LoadOutcome {
                    data: parsed.data,
                    source: LoadSource::Backup,
                    generation: parsed.generation,
                    fell_back: true,
                    source_version: parsed.source_version,
                })
            }
            (
                FileProbe::Valid {
                    bytes: p_bytes,
                    generation: p_gen,
                },
                FileProbe::Valid {
                    bytes: b_bytes,
                    generation: b_gen,
                },
            ) => {
                if p_gen >= b_gen {
                    let parsed = decode(&p_bytes, interner, &self.migrations)?;
                    Ok(LoadOutcome {
                        data: parsed.data,
                        source: LoadSource::Primary,
                        generation: parsed.generation,
                        fell_back: false,
                        source_version: parsed.source_version,
                    })
                } else {
                    let parsed = decode(&b_bytes, interner, &self.migrations)?;
                    Ok(LoadOutcome {
                        data: parsed.data,
                        source: LoadSource::Backup,
                        generation: parsed.generation,
                        fell_back: true,
                        source_version: parsed.source_version,
                    })
                }
            }
            (FileProbe::Corrupt(err), FileProbe::Missing)
            | (FileProbe::Missing, FileProbe::Corrupt(err)) => Err(err),
            (FileProbe::Corrupt(primary), FileProbe::Corrupt(backup)) => {
                Err(SaveError::BothSlotsCorrupt {
                    target,
                    primary: Box::new(primary),
                    backup: Box::new(backup),
                })
            }
        }
    }
}

/// Parses a canonical slot filename (`slot-<n>.sav` or `slot-<n>.sav.bak`) into its slot number.
fn parse_slot_filename(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("slot-")?;
    let digits = rest
        .strip_suffix(".sav.bak")
        .or_else(|| rest.strip_suffix(".sav"))?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    digits.parse::<u32>().ok()
}

enum MetaProbe {
    Missing,
    Valid {
        version: u32,
        generation: u64,
        size_bytes: u64,
    },
    Corrupt(SaveError),
}

fn probe_meta(path: &Path, expected_kind: SaveKind, migrations: &MigrationChain) -> MetaProbe {
    let bytes = match read_file_bounded(path) {
        Ok(None) => return MetaProbe::Missing,
        Ok(Some(b)) => b,
        Err(err) => return MetaProbe::Corrupt(err),
    };
    let size_bytes = bytes.len() as u64;
    let (header, _payload) = match parse_envelope(&bytes) {
        Ok(parsed) => parsed,
        Err(err) => return MetaProbe::Corrupt(err),
    };
    if header.kind != expected_kind {
        return MetaProbe::Corrupt(SaveError::UnexpectedKind {
            expected: expected_kind.as_str(),
            found: header.kind.as_str(),
        });
    }
    if !migrations.can_migrate(expected_kind, header.version) {
        return MetaProbe::Corrupt(SaveError::UnsupportedVersion {
            version: header.version,
            current: CURRENT_FORMAT_VERSION,
        });
    }
    MetaProbe::Valid {
        version: header.version,
        generation: header.generation,
        size_bytes,
    }
}

enum FileClassification {
    Missing,
    Valid { generation: u64 },
    FutureVersion { version: u32 },
    Corrupt { header_generation: Option<u64> },
}

struct SlotInspection {
    primary: FileClassification,
    backup: FileClassification,
    max_valid_gen: Option<u64>,
}

fn next_gen_from_inspection(target: SlotTarget, inspection: &SlotInspection) -> Result<u64> {
    if let FileClassification::FutureVersion { version, .. } = inspection.primary {
        return Err(SaveError::UnsupportedVersion {
            version,
            current: CURRENT_FORMAT_VERSION,
        });
    }
    let mut floor = inspection.max_valid_gen;
    if let FileClassification::Corrupt {
        header_generation: Some(hdr_gen),
    } = inspection.primary
    {
        floor = Some(floor.map_or(hdr_gen, |g| g.max(hdr_gen)));
    }
    match floor {
        Some(g) => g
            .checked_add(1)
            .ok_or(SaveError::GenerationOverflow { target }),
        None => Ok(1),
    }
}

enum FileProbe {
    Missing,
    Valid { bytes: Vec<u8>, generation: u64 },
    Corrupt(SaveError),
}

fn probe_file<T, F>(path: &Path, migrations: &MigrationChain, decode: &F) -> FileProbe
where
    F: Fn(&[u8], &mut Interner, &MigrationChain) -> Result<ParsedSave<T>>,
{
    match read_file_bounded(path) {
        Ok(None) => FileProbe::Missing,
        Ok(Some(bytes)) => {
            let mut scratch = Interner::new();
            match decode(&bytes, &mut scratch, migrations) {
                Ok(parsed) => FileProbe::Valid {
                    bytes,
                    generation: parsed.generation,
                },
                Err(err) => FileProbe::Corrupt(err),
            }
        }
        Err(err) => FileProbe::Corrupt(err),
    }
}

/// Reads a file up to `MAX_SAVE_BYTES + 1` bytes to prevent OOM on hostile/corrupt huge files.
/// Returns `Ok(None)` if the file does not exist.
fn read_file_bounded(path: &Path) -> Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(SaveError::Io {
                path: path.to_path_buf(),
                operation: "open",
                source,
            });
        }
    };

    let mut buf = Vec::new();
    let limit = (MAX_SAVE_BYTES as u64) + 1;
    file.take(limit)
        .read_to_end(&mut buf)
        .map_err(|source| SaveError::Io {
            path: path.to_path_buf(),
            operation: "read",
            source,
        })?;

    if buf.len() > MAX_SAVE_BYTES {
        return Err(SaveError::InputTooLarge {
            size: buf.len(),
            limit: MAX_SAVE_BYTES,
        });
    }

    Ok(Some(buf))
}

fn create_unique_temp_file(dir: &Path, target_path: &Path) -> Result<(PathBuf, File)> {
    let base_name = target_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("save");
    let pid = std::process::id();

    for _ in 0..64 {
        let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = dir.join(format!(".{base_name}.tmp.{pid}.{seq}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(source) => {
                return Err(SaveError::Io {
                    path: candidate,
                    operation: "create_temp",
                    source,
                });
            }
        }
    }

    Err(SaveError::Io {
        path: dir.to_path_buf(),
        operation: "create_temp",
        source: std::io::Error::new(
            ErrorKind::AlreadyExists,
            "failed to allocate unique temporary save file name",
        ),
    })
}

/// RAII cleanup guard ensuring temporary save files are never left behind on error.
struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(unix)]
fn sync_directory(dir: &Path) -> Result<()> {
    let handle = File::open(dir).map_err(|source| SaveError::Io {
        path: dir.to_path_buf(),
        operation: "open_dir_for_sync",
        source,
    })?;
    handle.sync_all().map_err(|source| SaveError::Io {
        path: dir.to_path_buf(),
        operation: "sync_dir",
        source,
    })
}

#[cfg(not(unix))]
fn sync_directory(_dir: &Path) -> Result<()> {
    // Windows NTFS does not allow File::open(dir) + FlushFileBuffers without
    // FILE_FLAG_BACKUP_SEMANTICS and elevated privileges. Documented honestly
    // in module docs and REPORT.md rather than claiming unsupported durability.
    Ok(())
}
