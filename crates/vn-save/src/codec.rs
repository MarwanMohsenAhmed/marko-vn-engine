//! Canonical v2 serialization and strict schema deserialization for run and profile saves.
//!
//! # v2 Names Table & Remapping
//! In format `v2`, `names` is a flat, lexicographically sorted array of unique strings
//! (`["name0", "name1", ...]`). Every interner-backed identifier in:
//! - `vars` keys and `Value::Id` values (in run vars, profile vars, and `CallFrame` locals)
//! - `StageState` (`background`, `actors[].actor`, `actors[].asset`, `audio` channels and cues),
//!   both in `GameState` and in `CallFrame::saved_stage`
//! - `clues`
//! - `CallFrame` `locals` keys
//! - `PersistentProfile` `seen_anchors` `(program, anchor)` pairs
//!
//! is serialized as a 0-based `u32` index into `names` and remapped on load through a
//! cloned trial [`Interner`]. The caller's [`Interner`] is updated only after every
//! validation check succeeds, guaranteeing zero interner pollution on corrupt saves.
//!
//! # Restore Boundary
//! Loading a run save validates the envelope, checksum, JSON syntax, schema,
//! interner remapping, `CallFrame` invariants, and `GameState` invariants (non-zero IDs,
//! non-zero `xoshiro256**` state, finite floats), returning a [`RunSaveData`]
//! containing `(GameState, StorySnapshot)`.
//!
//! `vn-save` deliberately does **not** construct a [`vn_story::StoryMachine`].
//! Validating [`StorySnapshot`] against a loaded [`vn_story::Program`] (matching
//! `program` ID, `program_hash`, call-stack node existence, and `max_call_depth`)
//! remains `vn-story`'s responsibility at restore time.

use std::collections::{BTreeMap, BTreeSet};

use vn_core::{FiniteF64, Id, Interner, Value};
use vn_state::{
    GameState, GameStateSnapshot, PersistentProfile, PersistentProfileSnapshot, StageActorSnapshot,
    StageStateSnapshot,
};
use vn_story::{CallFrame, StorySnapshot};

use crate::envelope::{
    format_envelope, parse_envelope, SaveKind, CURRENT_FORMAT_VERSION, MAX_SAVE_BYTES,
};
use crate::error::{Result, SaveError, SchemaErrorKind};
use crate::json::{parse_json, JsonValue, JsonWriter};
use crate::migrate::MigrationChain;

/// Canonical RNG algorithm tag for `vn-core`'s `xoshiro256**` generator.
pub const RNG_ALGO_XOSHIRO256SS_V1: &str = "xoshiro256ss-v1";

/// One serialized dialogue or narration entry from the engine's backlog ring buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedBacklogEntry {
    /// Stable story node [`Id`] of the `Say` frame.
    pub node: Id,
    /// Optional speaker [`Id`].
    pub speaker: Option<Id>,
    /// Optional portrait/face [`Id`].
    pub face: Option<Id>,
    /// Localization text key [`Id`].
    pub text: Id,
    /// Evaluated text interpolation arguments at the time the line was shown.
    pub text_args: BTreeMap<Id, Value>,
    /// Optional voice asset [`Id`].
    pub voice: Option<Id>,
}

/// Validated data restored from a run save file.
///
/// The caller pairs `state` and `story` with the active [`vn_story::Program`]
/// via [`vn_story::StoryMachine::from_snapshot`] to complete restore-time
/// validation (program ID, content hash, call-stack nodes, and depth).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSaveData {
    /// Restored, validated simulation state with interned IDs remapped into the caller's `Interner`.
    pub state: GameState,
    /// Restored story snapshot (`program`, `program_hash`, `call_stack`, `ended`).
    pub story: StorySnapshot,
    /// Restored dialogue backlog entries (oldest to newest), remapped into the caller's `Interner`.
    pub backlog: Vec<SavedBacklogEntry>,
}

/// Output of deserializing a single save payload buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSave<T> {
    /// Validated domain data.
    pub data: T,
    /// Monotonic generation recorded in the envelope and payload.
    pub generation: u64,
    /// Original format version on disk before any migrations ran.
    pub source_version: u32,
}

/// Deterministic v2 name table mapping resolved strings to canonical 0-based indices.
struct NameTable<'a> {
    names: Vec<&'a str>,
    lookup: BTreeMap<&'a str, u32>,
}

impl<'a> NameTable<'a> {
    fn from_set(set: BTreeSet<&'a str>) -> Result<Self> {
        let mut names = Vec::with_capacity(set.len());
        let mut lookup = BTreeMap::new();
        for (idx, name) in set.into_iter().enumerate() {
            let idx_u32 = u32::try_from(idx).map_err(|_| {
                SaveError::Schema(SchemaErrorKind::IntegerOverflow { field: "names" })
            })?;
            names.push(name);
            lookup.insert(name, idx_u32);
        }
        Ok(Self { names, lookup })
    }

    fn index_of(&self, id: Id, interner: &Interner) -> Result<u32> {
        let name = interner
            .resolve(id)
            .ok_or(SaveError::MissingVariableName { id })?;
        self.lookup
            .get(name)
            .copied()
            .ok_or(SaveError::MissingVariableName { id })
    }
}

/// Serializes a run save (`GameState` + `StorySnapshot`) into canonical v2 envelope bytes.
///
/// Output is 100% deterministic: fixed field order, compact JSON with zero
/// insignificant whitespace, lexicographically sorted `names`, and collections
/// sorted ascending by canonical `names` index.
pub fn serialize_run(
    generation: u64,
    state: &GameState,
    story: &StorySnapshot,
    interner: &Interner,
) -> Result<Vec<u8>> {
    serialize_run_with_backlog(generation, state, story, &[], interner)
}

/// Serializes a run save (`GameState` + `StorySnapshot` + dialogue backlog) into
/// canonical v2 envelope bytes.
///
/// When `backlog` is empty, the optional `"backlog"` JSON field is omitted so output is
/// byte-for-byte identical to [`serialize_run`].
pub fn serialize_run_with_backlog(
    generation: u64,
    state: &GameState,
    story: &StorySnapshot,
    backlog: &[SavedBacklogEntry],
    interner: &Interner,
) -> Result<Vec<u8>> {
    if Id::from_raw(story.program).is_none() {
        return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
            field: "program",
        }));
    }

    let snap = GameStateSnapshot::from_state(state);

    // Collect and validate all interner-backed IDs across state, stage, clues, and call_stack.
    let mut name_set: BTreeSet<&str> = BTreeSet::new();
    collect_vars_names(
        &snap.variables,
        interner,
        "vars",
        "vars.value",
        &mut name_set,
    )?;
    collect_stage_names(&snap.stage, interner, "stage", &mut name_set)?;
    for &clue_raw in &snap.clues {
        collect_raw_id_name(clue_raw, interner, "clues", &mut name_set)?;
    }

    for frame in &story.call_stack {
        if frame.return_node == Some(0) {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "call_stack",
            }));
        }
        collect_vars_names(
            &frame.locals,
            interner,
            "call_stack.locals",
            "call_stack.locals.value",
            &mut name_set,
        )?;
        if let Some(saved_stage) = &frame.saved_stage {
            collect_stage_names(
                saved_stage,
                interner,
                "call_stack.saved_stage",
                &mut name_set,
            )?;
        }
    }

    for entry in backlog {
        if !entry.node.is_valid() {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "backlog.node",
            }));
        }
        collect_raw_id_name(entry.text.raw(), interner, "backlog.text", &mut name_set)?;
        if let Some(speaker) = entry.speaker {
            collect_raw_id_name(speaker.raw(), interner, "backlog.speaker", &mut name_set)?;
        }
        if let Some(face) = entry.face {
            collect_raw_id_name(face.raw(), interner, "backlog.face", &mut name_set)?;
        }
        if let Some(voice) = entry.voice {
            collect_raw_id_name(voice.raw(), interner, "backlog.voice", &mut name_set)?;
        }
        for (&arg_key, arg_val) in &entry.text_args {
            collect_raw_id_name(arg_key.raw(), interner, "backlog.text_args", &mut name_set)?;
            if let Value::Id(val_id) = arg_val {
                collect_raw_id_name(
                    val_id.raw(),
                    interner,
                    "backlog.text_args.value",
                    &mut name_set,
                )?;
            }
        }
    }

    let table = NameTable::from_set(name_set)?;

    // Build canonical sorted variable, clue, and stage projections by name index.
    let sorted_vars = index_and_sort_vars(&snap.variables, &table, interner, "vars")?;
    let mut sorted_clues = Vec::with_capacity(snap.clues.len());
    for &clue_raw in &snap.clues {
        let id =
            Id::from_raw(clue_raw).ok_or(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "clues",
            }))?;
        sorted_clues.push(table.index_of(id, interner)?);
    }
    sorted_clues.sort_unstable();

    let mut w = JsonWriter::new();
    w.push_char('{');
    w.write_key("version", false);
    w.write_u32(CURRENT_FORMAT_VERSION);

    w.write_key("kind", true);
    w.write_str(SaveKind::Run.as_str());

    w.write_key("generation", true);
    w.write_u64_str(generation);

    w.write_key("program", true);
    w.write_u32(story.program);

    w.write_key("program_hash", true);
    w.write_u64_str(story.program_hash);

    w.write_key("call_stack", true);
    w.push_char('[');
    for (i, frame) in story.call_stack.iter().enumerate() {
        if i > 0 {
            w.push_char(',');
        }
        write_call_frame(&mut w, frame, &table, interner)?;
    }
    w.push_char(']');

    w.write_key("ended", true);
    w.write_bool(story.ended);

    w.write_key("scene", true);
    w.write_u32(snap.scene);

    w.write_key("anchor", true);
    w.write_u32(snap.anchor);

    w.write_key("clock_minutes", true);
    w.write_u64_str(snap.clock_minutes);

    w.write_key("rng", true);
    w.write_str(RNG_ALGO_XOSHIRO256SS_V1);

    w.write_key("rng_state", true);
    w.push_char('[');
    for (i, &word) in snap.rng_state.iter().enumerate() {
        if i > 0 {
            w.push_char(',');
        }
        w.write_u64_str(word);
    }
    w.push_char(']');

    w.write_key("names", true);
    write_names_array(&mut w, &table.names);

    w.write_key("vars", true);
    write_indexed_vars_array(&mut w, &sorted_vars, &table, interner)?;

    w.write_key("clues", true);
    write_u32_array(&mut w, &sorted_clues);

    if !state.stage().is_empty() {
        w.write_key("stage", true);
        write_stage_snapshot(&mut w, &snap.stage, &table, interner)?;
    }

    if !backlog.is_empty() {
        w.write_key("backlog", true);
        write_backlog_array(&mut w, backlog, &table, interner)?;
    }

    w.push_char('}');

    let payload = w.into_string();
    let bytes = format_envelope(CURRENT_FORMAT_VERSION, SaveKind::Run, generation, &payload);
    if bytes.len() > MAX_SAVE_BYTES {
        return Err(SaveError::InputTooLarge {
            size: bytes.len(),
            limit: MAX_SAVE_BYTES,
        });
    }
    Ok(bytes)
}

/// Serializes a persistent player profile into canonical v2 envelope bytes.
pub fn serialize_profile(
    generation: u64,
    profile: &PersistentProfile,
    interner: &Interner,
) -> Result<Vec<u8>> {
    let snap = PersistentProfileSnapshot::from_profile(profile);

    for &ach in &snap.achievements {
        if ach == 0 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "achievements",
            }));
        }
    }

    let mut name_set: BTreeSet<&str> = BTreeSet::new();
    for &(prog_raw, anchor_raw) in &snap.seen_anchors {
        collect_raw_id_name(prog_raw, interner, "seen", &mut name_set)?;
        collect_raw_id_name(anchor_raw, interner, "seen", &mut name_set)?;
    }
    collect_vars_names(
        &snap.variables,
        interner,
        "vars",
        "vars.value",
        &mut name_set,
    )?;

    let table = NameTable::from_set(name_set)?;

    let mut sorted_seen = Vec::with_capacity(snap.seen_anchors.len());
    for &(prog_raw, anchor_raw) in &snap.seen_anchors {
        let p =
            Id::from_raw(prog_raw).ok_or(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "seen",
            }))?;
        let a =
            Id::from_raw(anchor_raw).ok_or(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "seen",
            }))?;
        sorted_seen.push((table.index_of(p, interner)?, table.index_of(a, interner)?));
    }
    sorted_seen.sort_unstable();

    let sorted_vars = index_and_sort_vars(&snap.variables, &table, interner, "vars")?;

    let mut w = JsonWriter::new();
    w.push_char('{');
    w.write_key("version", false);
    w.write_u32(CURRENT_FORMAT_VERSION);

    w.write_key("kind", true);
    w.write_str(SaveKind::Profile.as_str());

    w.write_key("generation", true);
    w.write_u64_str(generation);

    w.write_key("seen", true);
    write_u32_pair_array(&mut w, &sorted_seen);

    w.write_key("achievements", true);
    write_u32_array(&mut w, &snap.achievements);

    w.write_key("names", true);
    write_names_array(&mut w, &table.names);

    w.write_key("vars", true);
    write_indexed_vars_array(&mut w, &sorted_vars, &table, interner)?;

    w.write_key("completed_playthroughs", true);
    w.write_u32(snap.completed_playthroughs);

    w.push_char('}');

    let payload = w.into_string();
    let bytes = format_envelope(
        CURRENT_FORMAT_VERSION,
        SaveKind::Profile,
        generation,
        &payload,
    );
    if bytes.len() > MAX_SAVE_BYTES {
        return Err(SaveError::InputTooLarge {
            size: bytes.len(),
            limit: MAX_SAVE_BYTES,
        });
    }
    Ok(bytes)
}

/// Deserializes and validates a run save using the standard production migration chain.
///
/// Names are interned through a trial clone of `interner` and committed only after
/// full validation succeeds, so a corrupt or rejected save never pollutes `interner`.
pub fn deserialize_run(bytes: &[u8], interner: &mut Interner) -> Result<ParsedSave<RunSaveData>> {
    deserialize_run_with_migrations(bytes, interner, &MigrationChain::standard())
}

/// Deserializes and validates a run save using a custom [`MigrationChain`].
pub fn deserialize_run_with_migrations(
    bytes: &[u8],
    interner: &mut Interner,
    migrations: &MigrationChain,
) -> Result<ParsedSave<RunSaveData>> {
    let (header, payload_str) = parse_envelope(bytes)?;
    if header.kind != SaveKind::Run {
        return Err(SaveError::UnexpectedKind {
            expected: SaveKind::Run.as_str(),
            found: header.kind.as_str(),
        });
    }
    if !migrations.can_migrate(SaveKind::Run, header.version) {
        return Err(SaveError::UnsupportedVersion {
            version: header.version,
            current: CURRENT_FORMAT_VERSION,
        });
    }

    let raw_json = parse_json(payload_str)?;
    verify_envelope_matches_payload(&raw_json, header.version, SaveKind::Run, header.generation)?;

    let migrated = migrations.migrate_to_current(SaveKind::Run, header.version, raw_json)?;
    let mut obj = expect_object(migrated, "root")?;

    // Validate top-level v2 metadata strictly.
    let version = take_u32(&mut obj, "version")?;
    if version != CURRENT_FORMAT_VERSION {
        return Err(SaveError::Schema(SchemaErrorKind::VersionMismatch {
            header: CURRENT_FORMAT_VERSION,
            payload: version,
        }));
    }
    let kind_str = take_string(&mut obj, "kind")?;
    if kind_str != SaveKind::Run.as_str() {
        return Err(SaveError::Schema(SchemaErrorKind::KindMismatch {
            header: SaveKind::Run.as_str(),
            payload: kind_str,
        }));
    }
    let generation = take_u64_str(&mut obj, "generation")?;
    if generation != header.generation {
        return Err(SaveError::Schema(SchemaErrorKind::GenerationMismatch {
            header: header.generation,
            payload: generation,
        }));
    }

    let program = take_u32(&mut obj, "program")?;
    if program == 0 {
        return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
            field: "program",
        }));
    }
    let program_hash = take_u64_str(&mut obj, "program_hash")?;
    let ended = take_bool(&mut obj, "ended")?;
    let scene = take_u32(&mut obj, "scene")?;
    let anchor = take_u32(&mut obj, "anchor")?;
    let clock_minutes = take_u64_str(&mut obj, "clock_minutes")?;

    let rng_algo = take_string(&mut obj, "rng")?;
    if rng_algo != RNG_ALGO_XOSHIRO256SS_V1 {
        return Err(SaveError::Schema(SchemaErrorKind::UnknownRngAlgorithm {
            algorithm: rng_algo,
        }));
    }
    let rng_state = take_rng_state(&mut obj)?;

    // Parse v2 flat names table and build trial Interner so caller's Interner is never polluted.
    let names = take_v2_names_table(&mut obj)?;
    let mut trial = interner.clone();
    let mut index_to_id = Vec::with_capacity(names.len());
    for name in &names {
        let id = trial
            .try_intern(name)
            .map_err(|source| SaveError::StateValidation { source })?;
        index_to_id.push(id);
    }

    let call_stack = take_v2_call_stack(&mut obj, &index_to_id)?;
    let remapped_vars = take_v2_vars(&mut obj, "vars", "vars.value", &index_to_id)?;
    let clues = take_v2_clues(&mut obj, &index_to_id)?;
    let stage = take_optional_v2_stage(&mut obj, "stage", &index_to_id)?;
    let backlog = take_optional_v2_backlog(&mut obj, "backlog", &index_to_id)?;

    reject_unknown_fields(&obj)?;

    // Validate full GameState invariants before committing trial Interner.
    let final_snap = GameStateSnapshot {
        variables: remapped_vars,
        clock_minutes,
        rng_state,
        scene,
        anchor,
        stage,
        clues,
    };
    let state = GameState::from_snapshot(&final_snap)
        .map_err(|source| SaveError::StateValidation { source })?;

    let story = StorySnapshot {
        program,
        program_hash,
        call_stack,
        ended,
    };

    // All validation passed; atomically commit trial Interner.
    *interner = trial;

    Ok(ParsedSave {
        data: RunSaveData {
            state,
            story,
            backlog,
        },
        generation,
        source_version: header.version,
    })
}

/// Deserializes and validates a profile save using the standard production migration chain.
///
/// Names are interned through a trial clone of `interner` and committed only after
/// full validation succeeds, so a corrupt or rejected save never pollutes `interner`.
pub fn deserialize_profile(
    bytes: &[u8],
    interner: &mut Interner,
) -> Result<ParsedSave<PersistentProfile>> {
    deserialize_profile_with_migrations(bytes, interner, &MigrationChain::standard())
}

/// Deserializes and validates a profile save using a custom [`MigrationChain`].
pub fn deserialize_profile_with_migrations(
    bytes: &[u8],
    interner: &mut Interner,
    migrations: &MigrationChain,
) -> Result<ParsedSave<PersistentProfile>> {
    let (header, payload_str) = parse_envelope(bytes)?;
    if header.kind != SaveKind::Profile {
        return Err(SaveError::UnexpectedKind {
            expected: SaveKind::Profile.as_str(),
            found: header.kind.as_str(),
        });
    }
    if !migrations.can_migrate(SaveKind::Profile, header.version) {
        return Err(SaveError::UnsupportedVersion {
            version: header.version,
            current: CURRENT_FORMAT_VERSION,
        });
    }

    let raw_json = parse_json(payload_str)?;
    verify_envelope_matches_payload(
        &raw_json,
        header.version,
        SaveKind::Profile,
        header.generation,
    )?;

    let migrated = migrations.migrate_to_current(SaveKind::Profile, header.version, raw_json)?;
    let mut obj = expect_object(migrated, "root")?;

    let version = take_u32(&mut obj, "version")?;
    if version != CURRENT_FORMAT_VERSION {
        return Err(SaveError::Schema(SchemaErrorKind::VersionMismatch {
            header: CURRENT_FORMAT_VERSION,
            payload: version,
        }));
    }
    let kind_str = take_string(&mut obj, "kind")?;
    if kind_str != SaveKind::Profile.as_str() {
        return Err(SaveError::Schema(SchemaErrorKind::KindMismatch {
            header: SaveKind::Profile.as_str(),
            payload: kind_str,
        }));
    }
    let generation = take_u64_str(&mut obj, "generation")?;
    if generation != header.generation {
        return Err(SaveError::Schema(SchemaErrorKind::GenerationMismatch {
            header: header.generation,
            payload: generation,
        }));
    }

    let names = take_v2_names_table(&mut obj)?;
    let mut trial = interner.clone();
    let mut index_to_id = Vec::with_capacity(names.len());
    for name in &names {
        let id = trial
            .try_intern(name)
            .map_err(|source| SaveError::StateValidation { source })?;
        index_to_id.push(id);
    }

    let seen_anchors = take_v2_seen_pairs(&mut obj, "seen", &index_to_id)?;
    let achievements = take_u32_vec(&mut obj, "achievements")?;
    if achievements.contains(&0) {
        return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
            field: "achievements",
        }));
    }
    let remapped_vars = take_v2_vars(&mut obj, "vars", "vars.value", &index_to_id)?;
    let completed_playthroughs = take_u32(&mut obj, "completed_playthroughs")?;

    reject_unknown_fields(&obj)?;

    let final_snap = PersistentProfileSnapshot {
        seen_anchors,
        achievements,
        variables: remapped_vars,
        completed_playthroughs,
    };
    let profile = PersistentProfile::from_snapshot(&final_snap)
        .map_err(|source| SaveError::StateValidation { source })?;

    // All validation passed; atomically commit trial Interner.
    *interner = trial;

    Ok(ParsedSave {
        data: profile,
        generation,
        source_version: header.version,
    })
}

/// Validates envelope header metadata against the top-level JSON fields before migration.
fn verify_envelope_matches_payload(
    json: &JsonValue,
    header_version: u32,
    header_kind: SaveKind,
    header_generation: u64,
) -> Result<()> {
    let JsonValue::Object(map) = json else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "root",
            expected: "object",
            found: json.type_name(),
        }));
    };

    let version_val =
        map.get("version")
            .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
                field: "version",
            }))?;
    let payload_version = parse_u32_value(version_val, "version")?;
    if payload_version != header_version {
        return Err(SaveError::Schema(SchemaErrorKind::VersionMismatch {
            header: header_version,
            payload: payload_version,
        }));
    }

    let kind_val = map
        .get("kind")
        .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
            field: "kind",
        }))?;
    let JsonValue::Str(payload_kind) = kind_val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "kind",
            expected: "string",
            found: kind_val.type_name(),
        }));
    };
    if payload_kind != header_kind.as_str() {
        return Err(SaveError::Schema(SchemaErrorKind::KindMismatch {
            header: header_kind.as_str(),
            payload: payload_kind.clone(),
        }));
    }

    let gen_val =
        map.get("generation")
            .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
                field: "generation",
            }))?;
    let payload_gen = parse_u64_str_value(gen_val, "generation")?;
    if payload_gen != header_generation {
        return Err(SaveError::Schema(SchemaErrorKind::GenerationMismatch {
            header: header_generation,
            payload: payload_gen,
        }));
    }

    Ok(())
}

fn collect_raw_id_name<'a>(
    raw: u32,
    interner: &'a Interner,
    field: &'static str,
    out: &mut BTreeSet<&'a str>,
) -> Result<()> {
    let id =
        Id::from_raw(raw).ok_or(SaveError::Schema(SchemaErrorKind::InvalidZeroId { field }))?;
    let name = interner
        .resolve(id)
        .ok_or(SaveError::MissingVariableName { id })?;
    out.insert(name);
    Ok(())
}

fn collect_value_names<'a>(
    value: &Value,
    interner: &'a Interner,
    field: &'static str,
    out: &mut BTreeSet<&'a str>,
) -> Result<()> {
    if let Value::Id(id) = value {
        if !id.is_valid() {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId { field }));
        }
        let name = interner
            .resolve(*id)
            .ok_or(SaveError::MissingVariableName { id: *id })?;
        out.insert(name);
    }
    Ok(())
}

fn collect_vars_names<'a>(
    vars: &[(u32, Value)],
    interner: &'a Interner,
    key_field: &'static str,
    value_field: &'static str,
    out: &mut BTreeSet<&'a str>,
) -> Result<()> {
    let mut seen_keys = BTreeSet::new();
    for (raw_id, value) in vars {
        if !seen_keys.insert(*raw_id) {
            return Err(SaveError::Schema(SchemaErrorKind::DuplicateVarId {
                raw_id: *raw_id,
            }));
        }
        collect_raw_id_name(*raw_id, interner, key_field, out)?;
        collect_value_names(value, interner, value_field, out)?;
    }
    Ok(())
}

fn collect_stage_names<'a>(
    stage: &StageStateSnapshot,
    interner: &'a Interner,
    field: &'static str,
    out: &mut BTreeSet<&'a str>,
) -> Result<()> {
    if stage.background != 0 {
        collect_raw_id_name(stage.background, interner, field, out)?;
    }
    for actor in &stage.actors {
        collect_raw_id_name(actor.actor, interner, field, out)?;
        collect_raw_id_name(actor.asset, interner, field, out)?;
    }
    for &(ch, cue) in &stage.audio {
        collect_raw_id_name(ch, interner, field, out)?;
        collect_raw_id_name(cue, interner, field, out)?;
    }
    Ok(())
}

fn index_and_sort_vars<'a>(
    vars: &'a [(u32, Value)],
    table: &NameTable<'_>,
    interner: &Interner,
    field: &'static str,
) -> Result<Vec<(u32, &'a Value)>> {
    let mut indexed = Vec::with_capacity(vars.len());
    for (raw_id, value) in vars {
        let id = Id::from_raw(*raw_id)
            .ok_or(SaveError::Schema(SchemaErrorKind::InvalidZeroId { field }))?;
        let idx = table.index_of(id, interner)?;
        indexed.push((idx, value));
    }
    indexed.sort_by_key(|(idx, _)| *idx);
    Ok(indexed)
}

fn write_u32_array(w: &mut JsonWriter, items: &[u32]) {
    w.push_char('[');
    for (i, &item) in items.iter().enumerate() {
        if i > 0 {
            w.push_char(',');
        }
        w.write_u32(item);
    }
    w.push_char(']');
}

fn write_names_array(w: &mut JsonWriter, names: &[&str]) {
    w.push_char('[');
    for (i, &name) in names.iter().enumerate() {
        if i > 0 {
            w.push_char(',');
        }
        w.write_str(name);
    }
    w.push_char(']');
}

fn write_indexed_vars_array(
    w: &mut JsonWriter,
    vars: &[(u32, &Value)],
    table: &NameTable<'_>,
    interner: &Interner,
) -> Result<()> {
    w.push_char('[');
    for (i, &(name_idx, value)) in vars.iter().enumerate() {
        if i > 0 {
            w.push_char(',');
        }
        w.push_char('[');
        w.write_u32(name_idx);
        w.push_char(',');
        write_typed_value(w, value, table, interner)?;
        w.push_char(']');
    }
    w.push_char(']');
    Ok(())
}

fn write_u32_pair_array(w: &mut JsonWriter, items: &[(u32, u32)]) {
    w.push_char('[');
    for (idx, &(a, b)) in items.iter().enumerate() {
        if idx > 0 {
            w.push_char(',');
        }
        w.push_char('[');
        w.write_u32(a);
        w.push_char(',');
        w.write_u32(b);
        w.push_char(']');
    }
    w.push_char(']');
}

fn write_typed_value(
    w: &mut JsonWriter,
    value: &Value,
    table: &NameTable<'_>,
    interner: &Interner,
) -> Result<()> {
    match value {
        Value::Null => {
            w.push_raw(r#"{"t":"null"}"#);
        }
        Value::Bool(b) => {
            w.push_raw(r#"{"t":"bool","v":"#);
            w.write_bool(*b);
            w.push_char('}');
        }
        Value::Int(i) => {
            w.push_raw(r#"{"t":"int","v":"#);
            w.write_i64_str(*i);
            w.push_char('}');
        }
        Value::Float(f) => {
            w.push_raw(r#"{"t":"float","v":"#);
            w.write_u64_str(f.to_bits());
            w.push_char('}');
        }
        Value::Str(s) => {
            w.push_raw(r#"{"t":"str","v":"#);
            w.write_str(s);
            w.push_char('}');
        }
        Value::Id(id) => {
            if !id.is_valid() {
                return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                    field: "vars.value",
                }));
            }
            let idx = table.index_of(*id, interner)?;
            w.push_raw(r#"{"t":"id","v":"#);
            w.write_u32(idx);
            w.push_char('}');
        }
    }
    Ok(())
}

fn write_call_frame(
    w: &mut JsonWriter,
    frame: &CallFrame,
    table: &NameTable<'_>,
    interner: &Interner,
) -> Result<()> {
    let sorted_locals = index_and_sort_vars(&frame.locals, table, interner, "call_stack.locals")?;

    w.push_char('{');
    w.write_key("return_node", false);
    match frame.return_node {
        Some(node) => w.write_u32(node),
        None => w.push_raw("null"),
    }

    w.write_key("locals", true);
    write_indexed_vars_array(w, &sorted_locals, table, interner)?;

    if let Some(saved_stage) = &frame.saved_stage {
        w.write_key("saved_stage", true);
        write_stage_snapshot(w, saved_stage, table, interner)?;
    }
    w.push_char('}');
    Ok(())
}

fn write_stage_snapshot(
    w: &mut JsonWriter,
    stage: &StageStateSnapshot,
    table: &NameTable<'_>,
    interner: &Interner,
) -> Result<()> {
    let mut actors = Vec::with_capacity(stage.actors.len());
    for a in &stage.actors {
        let actor_id =
            Id::from_raw(a.actor).ok_or(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "stage",
            }))?;
        let asset_id =
            Id::from_raw(a.asset).ok_or(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "stage",
            }))?;
        actors.push((
            table.index_of(actor_id, interner)?,
            table.index_of(asset_id, interner)?,
            a.layer,
            a.x,
            a.y,
        ));
    }
    actors.sort_by_key(|(actor_idx, ..)| *actor_idx);

    let mut audio = Vec::with_capacity(stage.audio.len());
    for &(ch_raw, cue_raw) in &stage.audio {
        let ch = Id::from_raw(ch_raw).ok_or(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
            field: "stage",
        }))?;
        let cue =
            Id::from_raw(cue_raw).ok_or(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "stage",
            }))?;
        audio.push((
            table.index_of(ch, interner)?,
            table.index_of(cue, interner)?,
        ));
    }
    audio.sort_by_key(|(ch_idx, _)| *ch_idx);

    w.push_char('{');
    w.write_key("background", false);
    if stage.background == 0 {
        w.push_raw("null");
    } else {
        let bg_id = Id::from_raw(stage.background).expect("checked non-zero");
        w.write_u32(table.index_of(bg_id, interner)?);
    }

    w.write_key("actors", true);
    w.push_char('[');
    for (i, &(actor_idx, asset_idx, layer, x, y)) in actors.iter().enumerate() {
        if i > 0 {
            w.push_char(',');
        }
        w.push_char('[');
        w.write_u32(actor_idx);
        w.push_char(',');
        w.write_u32(asset_idx);
        w.push_char(',');
        w.write_i64_str(i64::from(layer));
        w.push_char(',');
        w.write_i64_str(i64::from(x));
        w.push_char(',');
        w.write_i64_str(i64::from(y));
        w.push_char(']');
    }
    w.push_char(']');

    w.write_key("audio", true);
    write_u32_pair_array(w, &audio);
    w.push_char('}');
    Ok(())
}

fn expect_object(value: JsonValue, field: &'static str) -> Result<BTreeMap<String, JsonValue>> {
    match value {
        JsonValue::Object(map) => Ok(map),
        other => Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field,
            expected: "object",
            found: other.type_name(),
        })),
    }
}

fn reject_unknown_fields(obj: &BTreeMap<String, JsonValue>) -> Result<()> {
    if let Some(unknown) = obj.keys().next() {
        return Err(SaveError::Schema(SchemaErrorKind::UnknownField {
            field: unknown.clone(),
        }));
    }
    Ok(())
}

fn take_field(obj: &mut BTreeMap<String, JsonValue>, field: &'static str) -> Result<JsonValue> {
    obj.remove(field)
        .ok_or(SaveError::Schema(SchemaErrorKind::MissingField { field }))
}

fn take_bool(obj: &mut BTreeMap<String, JsonValue>, field: &'static str) -> Result<bool> {
    match take_field(obj, field)? {
        JsonValue::Bool(b) => Ok(b),
        other => Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field,
            expected: "boolean",
            found: other.type_name(),
        })),
    }
}

fn take_u32(obj: &mut BTreeMap<String, JsonValue>, field: &'static str) -> Result<u32> {
    let val = take_field(obj, field)?;
    parse_u32_value(&val, field)
}

fn parse_u32_value(val: &JsonValue, field: &'static str) -> Result<u32> {
    match val {
        JsonValue::Int(n) => u32::try_from(*n)
            .map_err(|_| SaveError::Schema(SchemaErrorKind::IntegerOverflow { field })),
        other => Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field,
            expected: "integer",
            found: other.type_name(),
        })),
    }
}

fn take_string(obj: &mut BTreeMap<String, JsonValue>, field: &'static str) -> Result<String> {
    match take_field(obj, field)? {
        JsonValue::Str(s) => Ok(s),
        other => Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field,
            expected: "string",
            found: other.type_name(),
        })),
    }
}

fn take_u64_str(obj: &mut BTreeMap<String, JsonValue>, field: &'static str) -> Result<u64> {
    let val = take_field(obj, field)?;
    parse_u64_str_value(&val, field)
}

fn parse_u64_str_value(val: &JsonValue, field: &'static str) -> Result<u64> {
    let JsonValue::Str(s) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field,
            expected: "decimal string",
            found: val.type_name(),
        }));
    };
    parse_strict_u64_decimal(s, field)
}

fn parse_strict_u64_decimal(s: &str, field: &'static str) -> Result<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
            field,
            reason: "expected unsigned decimal integer string",
        }));
    }
    if s.len() > 1 && s.starts_with('0') {
        return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
            field,
            reason: "leading zeros are not allowed in decimal strings",
        }));
    }
    s.parse::<u64>()
        .map_err(|_| SaveError::Schema(SchemaErrorKind::IntegerOverflow { field }))
}

fn parse_strict_i64_decimal(s: &str, field: &'static str) -> Result<i64> {
    let digits = s.strip_prefix('-').unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
            field,
            reason: "expected signed decimal integer string",
        }));
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
            field,
            reason: "leading zeros are not allowed in decimal strings",
        }));
    }
    if s == "-0" {
        return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
            field,
            reason: "negative zero is not allowed in integer strings",
        }));
    }
    s.parse::<i64>()
        .map_err(|_| SaveError::Schema(SchemaErrorKind::IntegerOverflow { field }))
}

fn take_u32_vec(obj: &mut BTreeMap<String, JsonValue>, field: &'static str) -> Result<Vec<u32>> {
    let val = take_field(obj, field)?;
    let JsonValue::Array(items) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field,
            expected: "array",
            found: val.type_name(),
        }));
    };
    let mut out = Vec::with_capacity(items.len());
    for item in &items {
        out.push(parse_u32_value(item, field)?);
    }
    Ok(out)
}

fn take_rng_state(obj: &mut BTreeMap<String, JsonValue>) -> Result<[u64; 4]> {
    let val = take_field(obj, "rng_state")?;
    let JsonValue::Array(items) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "rng_state",
            expected: "array of 4 decimal strings",
            found: val.type_name(),
        }));
    };
    if items.len() != 4 {
        return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
            field: "rng_state",
            reason: "xoshiro256ss-v1 requires exactly 4 state words",
        }));
    }
    Ok([
        parse_u64_str_value(&items[0], "rng_state")?,
        parse_u64_str_value(&items[1], "rng_state")?,
        parse_u64_str_value(&items[2], "rng_state")?,
        parse_u64_str_value(&items[3], "rng_state")?,
    ])
}

fn take_v2_names_table(obj: &mut BTreeMap<String, JsonValue>) -> Result<Vec<String>> {
    let val = take_field(obj, "names")?;
    let JsonValue::Array(entries) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "names",
            expected: "array",
            found: val.type_name(),
        }));
    };

    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let JsonValue::Str(name) = entry else {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field: "names",
                expected: "string",
                found: entry.type_name(),
            }));
        };
        if !seen.insert(name.clone()) {
            return Err(SaveError::Schema(SchemaErrorKind::DuplicateName { name }));
        }
        out.push(name);
    }
    Ok(out)
}

fn resolve_name_index(index: u32, index_to_id: &[Id], field: &'static str) -> Result<Id> {
    index_to_id
        .get(index as usize)
        .copied()
        .ok_or(SaveError::Schema(SchemaErrorKind::InvalidNameIndex {
            field,
            index,
            table_len: index_to_id.len(),
        }))
}

fn take_v2_vars(
    obj: &mut BTreeMap<String, JsonValue>,
    field: &'static str,
    value_field: &'static str,
    index_to_id: &[Id],
) -> Result<Vec<(u32, Value)>> {
    let val = take_field(obj, field)?;
    decode_v2_vars_array(val, field, value_field, index_to_id)
}

fn decode_v2_vars_array(
    val: JsonValue,
    field: &'static str,
    value_field: &'static str,
    index_to_id: &[Id],
) -> Result<Vec<(u32, Value)>> {
    let JsonValue::Array(entries) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field,
            expected: "array",
            found: val.type_name(),
        }));
    };

    let mut seen_indices = BTreeSet::new();
    let mut out = Vec::with_capacity(entries.len());

    for entry in entries {
        let JsonValue::Array(pair) = entry else {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field,
                expected: "[u32, typed_value] pair",
                found: entry.type_name(),
            }));
        };
        if pair.len() != 2 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
                field,
                reason: "each variable entry must be a 2-element [name_index, value] array",
            }));
        }
        let mut iter = pair.into_iter();
        let idx_val = iter.next().expect("checked len 2");
        let value_json = iter.next().expect("checked len 2");

        let name_idx = parse_u32_value(&idx_val, field)?;
        if !seen_indices.insert(name_idx) {
            return Err(SaveError::Schema(SchemaErrorKind::DuplicateVarId {
                raw_id: name_idx,
            }));
        }
        let id = resolve_name_index(name_idx, index_to_id, field)?;
        let value = decode_v2_typed_value(value_json, value_field, index_to_id)?;
        out.push((id.raw(), value));
    }

    Ok(out)
}

fn decode_v2_typed_value(
    json: JsonValue,
    field: &'static str,
    index_to_id: &[Id],
) -> Result<Value> {
    let mut obj = expect_object(json, field)?;
    let tag = take_string(&mut obj, "t")?;
    let value = match tag.as_str() {
        "null" => Value::Null,
        "bool" => match take_field(&mut obj, "v")? {
            JsonValue::Bool(b) => Value::Bool(b),
            other => {
                return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                    field: "vars.value.v",
                    expected: "bool",
                    found: other.type_name(),
                }));
            }
        },
        "int" => match take_field(&mut obj, "v")? {
            JsonValue::Str(s) => Value::Int(parse_strict_i64_decimal(&s, "vars.value.v")?),
            other => {
                return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                    field: "vars.value.v",
                    expected: "decimal string",
                    found: other.type_name(),
                }));
            }
        },
        "float" => match take_field(&mut obj, "v")? {
            JsonValue::Str(s) => {
                let bits = parse_strict_u64_decimal(&s, "vars.value.v")?;
                let raw = f64::from_bits(bits);
                let finite = FiniteF64::new(raw)
                    .map_err(|_| SaveError::Schema(SchemaErrorKind::NonFiniteFloatBits { bits }))?;
                Value::Float(finite)
            }
            other => {
                return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                    field: "vars.value.v",
                    expected: "decimal string",
                    found: other.type_name(),
                }));
            }
        },
        "str" => match take_field(&mut obj, "v")? {
            JsonValue::Str(s) => Value::Str(s),
            other => {
                return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                    field: "vars.value.v",
                    expected: "string",
                    found: other.type_name(),
                }));
            }
        },
        "id" => {
            let v = take_field(&mut obj, "v")?;
            let idx = parse_u32_value(&v, "vars.value.v")?;
            let id = resolve_name_index(idx, index_to_id, "vars.value.v")?;
            Value::Id(id)
        }
        _ => {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
                field: "vars.value.t",
                reason: "unknown typed value tag",
            }));
        }
    };

    reject_unknown_fields(&obj)?;
    Ok(value)
}

fn take_v2_call_stack(
    obj: &mut BTreeMap<String, JsonValue>,
    index_to_id: &[Id],
) -> Result<Vec<CallFrame>> {
    let val = take_field(obj, "call_stack")?;
    let JsonValue::Array(items) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "call_stack",
            expected: "array",
            found: val.type_name(),
        }));
    };

    let mut frames = Vec::with_capacity(items.len());
    for item in items {
        let mut frame_obj = expect_object(item, "call_stack")?;
        let return_node = match take_field(&mut frame_obj, "return_node")? {
            JsonValue::Null => None,
            other => {
                let raw = parse_u32_value(&other, "call_stack")?;
                if raw == 0 {
                    return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                        field: "call_stack",
                    }));
                }
                Some(raw)
            }
        };

        let mut locals = take_v2_vars(
            &mut frame_obj,
            "locals",
            "call_stack.locals.value",
            index_to_id,
        )?;
        // Normalize local order ascending by remapped Id to match StoryMachine::to_snapshot.
        locals.sort_by_key(|(raw_id, _)| *raw_id);

        let saved_stage = match frame_obj.remove("saved_stage") {
            None | Some(JsonValue::Null) => None,
            Some(stage_val) => {
                let stage_snap =
                    decode_v2_stage_object(stage_val, "call_stack.saved_stage", index_to_id)?;
                // Validate stage invariants before committing trial Interner.
                let _ = stage_snap
                    .to_stage()
                    .map_err(|source| SaveError::StateValidation { source })?;
                Some(stage_snap)
            }
        };

        reject_unknown_fields(&frame_obj)?;
        frames.push(CallFrame::new(return_node, locals, saved_stage));
    }

    Ok(frames)
}

fn take_v2_clues(obj: &mut BTreeMap<String, JsonValue>, index_to_id: &[Id]) -> Result<Vec<u32>> {
    let val = take_field(obj, "clues")?;
    let JsonValue::Array(items) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "clues",
            expected: "array",
            found: val.type_name(),
        }));
    };
    let mut out = Vec::with_capacity(items.len());
    for item in &items {
        let idx = parse_u32_value(item, "clues")?;
        let id = resolve_name_index(idx, index_to_id, "clues")?;
        out.push(id.raw());
    }
    Ok(out)
}

fn take_v2_seen_pairs(
    obj: &mut BTreeMap<String, JsonValue>,
    field: &'static str,
    index_to_id: &[Id],
) -> Result<Vec<(u32, u32)>> {
    let val = take_field(obj, field)?;
    let JsonValue::Array(items) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field,
            expected: "array",
            found: val.type_name(),
        }));
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let JsonValue::Array(pair) = item else {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field,
                expected: "[program_idx, anchor_idx] pair",
                found: item.type_name(),
            }));
        };
        if pair.len() != 2 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
                field,
                reason: "seen anchor entry must be a [program_idx, anchor_idx] pair",
            }));
        }
        let prog_idx = parse_u32_value(&pair[0], field)?;
        let anchor_idx = parse_u32_value(&pair[1], field)?;
        let prog_id = resolve_name_index(prog_idx, index_to_id, field)?;
        let anchor_id = resolve_name_index(anchor_idx, index_to_id, field)?;
        out.push((prog_id.raw(), anchor_id.raw()));
    }
    Ok(out)
}

fn take_optional_v2_stage(
    obj: &mut BTreeMap<String, JsonValue>,
    field: &'static str,
    index_to_id: &[Id],
) -> Result<StageStateSnapshot> {
    let Some(val) = obj.remove(field) else {
        return Ok(StageStateSnapshot::default());
    };
    decode_v2_stage_object(val, field, index_to_id)
}

fn decode_v2_stage_object(
    val: JsonValue,
    field: &'static str,
    index_to_id: &[Id],
) -> Result<StageStateSnapshot> {
    let mut map = expect_object(val, field)?;

    let background = match take_field(&mut map, "background")? {
        JsonValue::Null => 0,
        other => {
            let idx = parse_u32_value(&other, "background")?;
            resolve_name_index(idx, index_to_id, "background")?.raw()
        }
    };

    let actors_val = take_field(&mut map, "actors")?;
    let JsonValue::Array(actors_arr) = actors_val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "actors",
            expected: "array",
            found: actors_val.type_name(),
        }));
    };
    let mut actors = Vec::with_capacity(actors_arr.len());
    for entry in actors_arr {
        let items = match entry {
            JsonValue::Array(arr) if arr.len() == 5 => arr,
            _ => {
                return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                    field: "actors",
                    expected: "5-element actor array",
                    found: "invalid entry",
                }));
            }
        };
        let parse_i32 = |v: &JsonValue| -> Result<i32> {
            match v {
                JsonValue::Str(s) => {
                    let n = parse_strict_i64_decimal(s, "actors")?;
                    i32::try_from(n).map_err(|_| {
                        SaveError::Schema(SchemaErrorKind::IntegerOverflow { field: "actors" })
                    })
                }
                other => Err(SaveError::Schema(SchemaErrorKind::WrongType {
                    field: "actors",
                    expected: "i32 string",
                    found: other.type_name(),
                })),
            }
        };
        let actor_idx = parse_u32_value(&items[0], "actors")?;
        let asset_idx = parse_u32_value(&items[1], "actors")?;
        let actor_id = resolve_name_index(actor_idx, index_to_id, "actors")?;
        let asset_id = resolve_name_index(asset_idx, index_to_id, "actors")?;
        actors.push(StageActorSnapshot {
            actor: actor_id.raw(),
            asset: asset_id.raw(),
            layer: parse_i32(&items[2])?,
            x: parse_i32(&items[3])?,
            y: parse_i32(&items[4])?,
        });
    }

    let audio_val = take_field(&mut map, "audio")?;
    let JsonValue::Array(audio_arr) = audio_val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "audio",
            expected: "array",
            found: audio_val.type_name(),
        }));
    };
    let mut audio = Vec::with_capacity(audio_arr.len());
    for entry in audio_arr {
        let JsonValue::Array(pair) = entry else {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field: "audio",
                expected: "[channel_idx, cue_idx] pair",
                found: entry.type_name(),
            }));
        };
        if pair.len() != 2 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
                field: "audio",
                reason: "audio entry must be a [channel_idx, cue_idx] pair",
            }));
        }
        let ch_idx = parse_u32_value(&pair[0], "audio")?;
        let cue_idx = parse_u32_value(&pair[1], "audio")?;
        let ch_id = resolve_name_index(ch_idx, index_to_id, "audio")?;
        let cue_id = resolve_name_index(cue_idx, index_to_id, "audio")?;
        audio.push((ch_id.raw(), cue_id.raw()));
    }

    reject_unknown_fields(&map)?;
    Ok(StageStateSnapshot {
        background,
        actors,
        audio,
    })
}

fn write_backlog_array(
    w: &mut JsonWriter,
    backlog: &[SavedBacklogEntry],
    table: &NameTable<'_>,
    interner: &Interner,
) -> Result<()> {
    w.push_char('[');
    for (i, entry) in backlog.iter().enumerate() {
        if i > 0 {
            w.push_char(',');
        }
        w.push_char('{');
        w.write_key("node", false);
        w.write_u32(entry.node.raw());

        if let Some(speaker) = entry.speaker {
            w.write_key("speaker", true);
            w.write_u32(table.index_of(speaker, interner)?);
        }
        if let Some(face) = entry.face {
            w.write_key("face", true);
            w.write_u32(table.index_of(face, interner)?);
        }

        w.write_key("text", true);
        w.write_u32(table.index_of(entry.text, interner)?);

        if !entry.text_args.is_empty() {
            let mut sorted_args: Vec<(u32, &Value)> = Vec::with_capacity(entry.text_args.len());
            for (&arg_key, arg_val) in &entry.text_args {
                sorted_args.push((table.index_of(arg_key, interner)?, arg_val));
            }
            sorted_args.sort_by_key(|(idx, _)| *idx);
            w.write_key("text_args", true);
            write_indexed_vars_array(w, &sorted_args, table, interner)?;
        }

        if let Some(voice) = entry.voice {
            w.write_key("voice", true);
            w.write_u32(table.index_of(voice, interner)?);
        }
        w.push_char('}');
    }
    w.push_char(']');
    Ok(())
}

fn take_optional_v2_backlog(
    obj: &mut BTreeMap<String, JsonValue>,
    field: &'static str,
    index_to_id: &[Id],
) -> Result<Vec<SavedBacklogEntry>> {
    let Some(val) = obj.remove(field) else {
        return Ok(Vec::new());
    };
    let JsonValue::Array(items) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field,
            expected: "array",
            found: val.type_name(),
        }));
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let mut map = expect_object(item, "backlog")?;
        let node_raw = take_u32(&mut map, "node")?;
        let node =
            Id::from_raw(node_raw).ok_or(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "backlog.node",
            }))?;

        let speaker = match map.remove("speaker") {
            None | Some(JsonValue::Null) => None,
            Some(v) => {
                let idx = parse_u32_value(&v, "backlog.speaker")?;
                Some(resolve_name_index(idx, index_to_id, "backlog.speaker")?)
            }
        };
        let face = match map.remove("face") {
            None | Some(JsonValue::Null) => None,
            Some(v) => {
                let idx = parse_u32_value(&v, "backlog.face")?;
                Some(resolve_name_index(idx, index_to_id, "backlog.face")?)
            }
        };

        let text_idx = take_u32(&mut map, "text")?;
        let text = resolve_name_index(text_idx, index_to_id, "backlog.text")?;

        let text_args = if map.contains_key("text_args") {
            let pairs = take_v2_vars(
                &mut map,
                "text_args",
                "backlog.text_args.value",
                index_to_id,
            )?;
            let mut args_map = BTreeMap::new();
            for (raw_id, val) in pairs {
                let id = Id::from_raw(raw_id).ok_or(SaveError::Schema(
                    SchemaErrorKind::InvalidZeroId {
                        field: "backlog.text_args",
                    },
                ))?;
                args_map.insert(id, val);
            }
            args_map
        } else {
            BTreeMap::new()
        };

        let voice = match map.remove("voice") {
            None | Some(JsonValue::Null) => None,
            Some(v) => {
                let idx = parse_u32_value(&v, "backlog.voice")?;
                Some(resolve_name_index(idx, index_to_id, "backlog.voice")?)
            }
        };

        reject_unknown_fields(&map)?;
        out.push(SavedBacklogEntry {
            node,
            speaker,
            face,
            text,
            text_args,
            voice,
        });
    }
    Ok(out)
}
