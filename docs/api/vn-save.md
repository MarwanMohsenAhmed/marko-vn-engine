# `vn-save` API Summary

- **Version:** `0.1.0`
- **Purpose:** Deterministic, hostile-input-safe save/load and atomic persistence for the Marko VN Engine
- **Workspace dependencies:** `vn-core`, `vn-state`, `vn-story`
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-save/src/lib.rs` | `vn-save` — Deterministic, hostile-input-safe save/load and atomic persistence for the Marko VN Engine. |
| `checksum` | `crates/vn-save/src/checksum.rs` | Standard FNV-1a 64-bit checksum for save payload integrity. |
| `codec` | `crates/vn-save/src/codec.rs` | Canonical v2 serialization and strict schema deserialization for run and profile saves. |
| `envelope` | `crates/vn-save/src/envelope.rs` | Save file envelope framing, header parsing, and FNV-1a 64-bit verification. |
| `error` | `crates/vn-save/src/error.rs` | Strongly typed error definitions for `vn-save`. |
| `json` | `crates/vn-save/src/json.rs` | Strict, hostile-input-safe JSON parser and deterministic compact JSON writer. |
| `migrate` | `crates/vn-save/src/migrate.rs` | Versioned, pure, step-by-step payload migration framework. |
| `store` | `crates/vn-save/src/store.rs` | Atomic, crash-safe directory save store with backup, monotonic generations, lightweight metadata listing/deletion, and cross-instance lock serialization. |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const FNV1A64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325` | `checksum` | Standard FNV-1a 64-bit offset basis (`14695981039346656037`). |
| `pub const FNV1A64_PRIME: u64 = 0x0100_0000_01b3` | `checksum` | Standard FNV-1a 64-bit prime (`1099511628211`). |
| `pub const RNG_ALGO_XOSHIRO256SS_V1: &str = "xoshiro256ss-v1"` | `codec` | Canonical RNG algorithm tag for `vn-core`'s `xoshiro256**` generator. |
| `pub const ENVELOPE_MAGIC: &str = "marko-vn-save"` | `envelope` | Magic prefix identifying a Marko VN Engine save file. |
| `pub const CURRENT_FORMAT_VERSION: u32 = 2` | `envelope` | Current canonical save format version. |
| `pub const MAX_SAVE_BYTES: usize = 16 * 1024 * 1024` | `envelope` | Maximum permitted save file size in bytes (16 MiB). |
| `pub const MAX_JSON_DEPTH: usize = 64` | `json` | Maximum permitted JSON container nesting depth (`{` and `[`). |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `struct` | `RunSaveData` | `codec` | Validated data restored from a run save file. |
| `struct` | `ParsedSave` | `codec` | Output of deserializing a single save payload buffer. |
| `enum` | `SaveKind` | `envelope` | Discriminates between a per-playthrough run save and a cross-run profile save. |
| `struct` | `EnvelopeHeader` | `envelope` | Parsed fields of a save file's header line. |
| `enum` | `SlotTarget` | `error` | Identifies a logical save target within a [`crate::SaveStore`]. |
| `enum` | `ParseErrorKind` | `error` | Specific syntax or lexical violation reported by the strict JSON parser. |
| `enum` | `SchemaErrorKind` | `error` | Specific schema validation failure on a parsed save payload. |
| `enum` | `SaveError` | `error` | Unified, strongly typed error for all `vn-save` operations. |
| `type` | `Result` | `error` | Crate-wide result alias using [`SaveError`]. |
| `enum` | `JsonValue` | `json` | A strictly parsed JSON value for `vn-save` payloads and migrations. |
| `type` | `MigrationFn` | `migrate` | A pure migration step transforming a parsed payload from `v(n)` to `v(n+1)`. |
| `struct` | `MigrationChain` | `migrate` | Registry of sequential payload migration steps (`v(n) -> v(n+1)`). |
| `enum` | `LoadSource` | `store` | Indicates whether a loaded save came from the primary file or the backup file. |
| `struct` | `LoadOutcome` | `store` | Result of loading a save from [`SaveStore`], including provenance and fallback status. |
| `struct` | `SaveMeta` | `store` | Lightweight metadata for a run save slot discovered without full payload deserialization. |
| `struct` | `SaveStore` | `store` | Directory-backed atomic save store for run slots and the persistent profile. |

## Public Free Functions

- `pub fn fnv1a64(bytes: &[u8]) -> u64` (`checksum`) — Computes the standard FNV-1a 64-bit checksum over `bytes`.
- `pub fn serialize_run( generation: u64, state: &GameState, story: &StorySnapshot, interner: &Interner, ) -> Result<Vec<u8>>` (`codec`) — Serializes a run save (`GameState` + `StorySnapshot`) into canonical v2 envelope bytes.
- `pub fn serialize_profile( generation: u64, profile: &PersistentProfile, interner: &Interner, ) -> Result<Vec<u8>>` (`codec`) — Serializes a persistent player profile into canonical v2 envelope bytes.
- `pub fn deserialize_run(bytes: &[u8], interner: &mut Interner) -> Result<ParsedSave<RunSaveData>>` (`codec`) — Deserializes and validates a run save using the standard production migration chain.
- `pub fn deserialize_run_with_migrations( bytes: &[u8], interner: &mut Interner, migrations: &MigrationChain, ) -> Result<ParsedSave<RunSaveData>>` (`codec`) — Deserializes and validates a run save using a custom [`MigrationChain`].
- `pub fn deserialize_profile( bytes: &[u8], interner: &mut Interner, ) -> Result<ParsedSave<PersistentProfile>>` (`codec`) — Deserializes and validates a profile save using the standard production migration chain.
- `pub fn deserialize_profile_with_migrations( bytes: &[u8], interner: &mut Interner, migrations: &MigrationChain, ) -> Result<ParsedSave<PersistentProfile>>` (`codec`) — Deserializes and validates a profile save using a custom [`MigrationChain`].
- `pub fn format_envelope(version: u32, kind: SaveKind, generation: u64, payload: &str) -> Vec<u8>` (`envelope`) — Formats a complete save envelope (`header + "\n" + payload`) as UTF-8 bytes.
- `pub fn parse_envelope_header(bytes: &[u8]) -> Result<EnvelopeHeader>` (`envelope`) — Parses only the envelope header line (`version`, `kind`, `generation`, and `fnv1a64` when present) without decoding or checksumming the payload.
- `pub fn parse_envelope(bytes: &[u8]) -> Result<(EnvelopeHeader, &str)>` (`envelope`) — Validates size, UTF-8 encoding, envelope header syntax, and FNV-1a 64-bit checksum, returning the parsed [`EnvelopeHeader`] and the exact payload UTF-8 slice.
- `pub fn parse_json(input: &str) -> Result<JsonValue>` (`json`) — Parses a complete UTF-8 JSON document strictly according to `vn-save` rules.
- `pub fn migrate_run_v1_to_v2(payload: JsonValue) -> Result<JsonValue>` (`migrate`) — Pure `v1 -> v2` migration for run saves.
- `pub fn migrate_profile_v1_to_v2(payload: JsonValue) -> Result<JsonValue>` (`migrate`) — Pure `v1 -> v2` migration for persistent profile saves.

## Type Methods

### `JsonValue`

- `pub const fn type_name(&self) -> &'static str` — Returns a static JSON type name for diagnostics.

### `MigrationChain`

- `pub fn standard() -> Self` — Returns the standard production migration chain for [`CURRENT_FORMAT_VERSION`].
- `pub fn register( &mut self, kind: SaveKind, from_version: u32, migrate: MigrationFn, ) -> Result<()>` — Registers a migration step from `from_version` to `from_version + 1` for `kind`.
- `pub fn can_migrate(&self, kind: SaveKind, version: u32) -> bool` — Returns `true` if `version` is [`CURRENT_FORMAT_VERSION`] or has a complete step-by-step migration chain to [`CURRENT_FORMAT_VERSION`].
- `pub fn migrate_to_current( &self, kind: SaveKind, start_version: u32, mut payload: JsonValue, ) -> Result<JsonValue>` — Runs registered migration steps sequentially from `start_version` up to [`CURRENT_FORMAT_VERSION`].

### `SaveKind`

- `pub const fn as_str(self) -> &'static str` — Returns the canonical wire string for this save kind (`"run"` or `"profile"`).
- `pub fn parse(raw: &str) -> Result<Self>` — Parses a wire save kind string.

### `SaveStore`

- `pub fn open(root: impl Into<PathBuf>) -> Result<Self>` — Opens (creating if absent) a save store rooted at `root` using [`MigrationChain::standard`].
- `pub fn with_migrations(root: impl Into<PathBuf>, migrations: MigrationChain) -> Result<Self>` — Opens (creating if absent) a save store rooted at `root` using a custom [`MigrationChain`].
- `pub fn root(&self) -> &Path` — Returns the root directory of this save store.
- `pub fn slot_path(&self, slot: u32) -> PathBuf` — Returns the primary file path for run `slot` (`slot-<slot>.sav`).
- `pub fn slot_backup_path(&self, slot: u32) -> PathBuf` — Returns the backup file path for run `slot` (`slot-<slot>.sav.bak`).
- `pub fn profile_path(&self) -> PathBuf` — Returns the primary file path for the persistent profile (`profile.sav`).
- `pub fn profile_backup_path(&self) -> PathBuf` — Returns the backup file path for the persistent profile (`profile.sav.bak`).
- `pub fn has_profile(&self) -> bool` — Returns `true` if either the primary or backup profile file currently exists on disk.
- `pub fn list_slots(&self) -> Result<Vec<SaveMeta>>` — Lists lightweight [`SaveMeta`] for all valid run slots in ascending slot order without performing full JSON deserialization.
- `pub fn slot_meta(&self, slot: u32) -> Result<SaveMeta>` — Inspects lightweight [`SaveMeta`] for a single run `slot` without performing full JSON deserialization.
- `pub fn delete_slot(&self, slot: u32) -> Result<bool>` — Deletes both primary and backup files for run `slot` without deserializing them.
- `pub fn delete_profile(&self) -> Result<bool>` — Deletes both primary and backup profile files without deserializing them.
- `pub fn next_run_generation(&self, slot: u32) -> Result<u64>` — Computes the next monotonic generation (`max(valid existing) + 1`, or `1` if none) for run `slot`.
- `pub fn next_profile_generation(&self) -> Result<u64>` — Computes the next monotonic generation (`max(valid existing) + 1`, or `1` if none) for the persistent profile.
- `pub fn save_run( &self, slot: u32, generation: u64, state: &GameState, story: &StorySnapshot, interner: &Interner, ) -> Result<()>` — Atomically saves a run (`GameState` + `StorySnapshot`) to `slot` with explicit `generation`.
- `pub fn save_profile( &self, generation: u64, profile: &PersistentProfile, interner: &Interner, ) -> Result<()>` — Atomically saves the persistent player profile with explicit `generation`.
- `pub fn load_run(&self, slot: u32, interner: &mut Interner) -> Result<LoadOutcome<RunSaveData>>` — Loads run `slot`, validating both primary and backup when present and selecting the newest valid generation.
- `pub fn load_profile(&self, interner: &mut Interner) -> Result<LoadOutcome<PersistentProfile>>` — Loads the persistent player profile, validating both primary and backup when present and selecting the newest valid generation.
