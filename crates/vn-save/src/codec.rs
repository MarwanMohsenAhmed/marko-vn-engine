//! Canonical v1 serialization and strict schema deserialization for run and profile saves.
//!
//! # Restore Boundary
//! Loading a run save validates the envelope, checksum, JSON syntax, schema,
//! variable interner remapping, and `GameState` invariants (non-zero IDs,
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

/// Validated data restored from a run save file.
///
/// The caller pairs `state` and `story` with the active [`vn_story::Program`]
/// via [`vn_story::StoryMachine::from_snapshot`] to complete restore-time
/// validation (program ID, content hash, call-stack nodes, and depth).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSaveData {
    /// Restored, validated simulation state with variable IDs remapped into the caller's `Interner`.
    pub state: GameState,
    /// Restored story snapshot (`program`, `program_hash`, `call_stack`).
    pub story: StorySnapshot,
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

/// Serializes a run save (`GameState` + `StorySnapshot`) into canonical v1 envelope bytes.
///
/// Output is 100% deterministic: fixed field order, compact JSON with zero
/// insignificant whitespace, and `names`/`vars` sorted ascending by raw ID.
pub fn serialize_run(
    generation: u64,
    state: &GameState,
    story: &StorySnapshot,
    interner: &Interner,
) -> Result<Vec<u8>> {
    if Id::from_raw(story.program).is_none() {
        return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
            field: "program",
        }));
    }
    let mut raw_call_stack = Vec::with_capacity(story.call_stack.len());
    for frame in &story.call_stack {
        match frame.return_node {
            Some(0) => {
                return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                    field: "call_stack",
                }));
            }
            Some(node) => raw_call_stack.push(node),
            None => {}
        }
    }

    let snap = GameStateSnapshot::from_state(state);
    let names = collect_var_names(&snap.variables, interner)?;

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
    write_u32_array(&mut w, &raw_call_stack);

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
    write_names_array(&mut w, &names);

    w.write_key("vars", true);
    write_vars_array(&mut w, &snap.variables);

    if !state.stage().is_empty() {
        w.write_key("stage", true);
        write_stage_snapshot(&mut w, &snap.stage);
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

/// Serializes a persistent player profile into canonical v1 envelope bytes.
///
/// Note: `PersistentProfile` currently stores `seen_anchors` as a flat ID set
/// without a program dimension, assuming one profile per game pack until
/// `vn-state` introduces program-scoped seen sets.
pub fn serialize_profile(
    generation: u64,
    profile: &PersistentProfile,
    interner: &Interner,
) -> Result<Vec<u8>> {
    let snap = PersistentProfileSnapshot::from_profile(profile);
    let names = collect_var_names(&snap.variables, interner)?;

    let mut w = JsonWriter::new();
    w.push_char('{');
    w.write_key("version", false);
    w.write_u32(CURRENT_FORMAT_VERSION);

    w.write_key("kind", true);
    w.write_str(SaveKind::Profile.as_str());

    w.write_key("generation", true);
    w.write_u64_str(generation);

    w.write_key("seen", true);
    write_u32_pair_array(&mut w, &snap.seen_anchors);

    w.write_key("achievements", true);
    write_u32_array(&mut w, &snap.achievements);

    w.write_key("names", true);
    write_names_array(&mut w, &names);

    w.write_key("vars", true);
    write_vars_array(&mut w, &snap.variables);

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
/// Variable names are interned into `interner` only after full validation succeeds,
/// so a corrupt or rejected save never pollutes `interner`.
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

    // Validate all required v1 fields strictly.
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
    let call_stack = take_u32_vec(&mut obj, "call_stack")?;
    if call_stack.contains(&0) {
        return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
            field: "call_stack",
        }));
    }
    let ended = match obj.remove("ended") {
        None => false,
        Some(JsonValue::Bool(b)) => b,
        Some(other) => {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field: "ended",
                expected: "boolean",
                found: other.type_name(),
            }));
        }
    };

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

    let names_map = take_names_table(&mut obj)?;
    let named_vars = take_named_vars(&mut obj, &names_map)?;
    let stage = take_optional_stage(&mut obj)?;

    reject_unknown_fields(&obj)?;

    // Pre-validate GameState invariants (especially RNG != all-zeros) before mutating `interner`.
    let preflight_vars: Vec<(u32, Value)> = named_vars
        .iter()
        .enumerate()
        .map(|(idx, (_, v))| ((idx + 1) as u32, v.clone()))
        .collect();
    let preflight_snap = GameStateSnapshot {
        variables: preflight_vars,
        clock_minutes,
        rng_state,
        scene,
        anchor,
        stage: stage.clone(),
        clues: Vec::new(),
    };
    let _ = GameState::from_snapshot(&preflight_snap)
        .map_err(|source| SaveError::StateValidation { source })?;

    // Validation succeeded; now remap variable names through the caller's Interner.
    let mut remapped_vars = Vec::with_capacity(named_vars.len());
    for (name, value) in named_vars {
        let id = interner
            .try_intern(&name)
            .map_err(|source| SaveError::StateValidation { source })?;
        remapped_vars.push((id.raw(), value));
    }

    let final_snap = GameStateSnapshot {
        variables: remapped_vars,
        clock_minutes,
        rng_state,
        scene,
        anchor,
        stage,
        clues: Vec::new(),
    };
    let state = GameState::from_snapshot(&final_snap)
        .map_err(|source| SaveError::StateValidation { source })?;

    let story = StorySnapshot {
        program,
        program_hash,
        call_stack: call_stack.into_iter().map(CallFrame::return_only).collect(),
        ended,
    };

    Ok(ParsedSave {
        data: RunSaveData { state, story },
        generation,
        source_version: header.version,
    })
}

/// Deserializes and validates a profile save using the standard production migration chain.
///
/// Variable names are interned into `interner` only after full validation succeeds.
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

    let seen_anchors = take_seen_pairs(&mut obj, "seen")?;
    let achievements = take_u32_vec(&mut obj, "achievements")?;
    let names_map = take_names_table(&mut obj)?;
    let named_vars = take_named_vars(&mut obj, &names_map)?;
    let completed_playthroughs = take_u32(&mut obj, "completed_playthroughs")?;

    reject_unknown_fields(&obj)?;

    // Pre-validate PersistentProfile invariants before mutating `interner`.
    let preflight_vars: Vec<(u32, Value)> = named_vars
        .iter()
        .enumerate()
        .map(|(idx, (_, v))| ((idx + 1) as u32, v.clone()))
        .collect();
    let preflight_snap = PersistentProfileSnapshot {
        seen_anchors: seen_anchors.clone(),
        achievements: achievements.clone(),
        variables: preflight_vars,
        completed_playthroughs,
    };
    let _ = PersistentProfile::from_snapshot(&preflight_snap)
        .map_err(|source| SaveError::StateValidation { source })?;

    let mut remapped_vars = Vec::with_capacity(named_vars.len());
    for (name, value) in named_vars {
        let id = interner
            .try_intern(&name)
            .map_err(|source| SaveError::StateValidation { source })?;
        remapped_vars.push((id.raw(), value));
    }

    let final_snap = PersistentProfileSnapshot {
        seen_anchors,
        achievements,
        variables: remapped_vars,
        completed_playthroughs,
    };
    let profile = PersistentProfile::from_snapshot(&final_snap)
        .map_err(|source| SaveError::StateValidation { source })?;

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

fn collect_var_names<'a>(
    vars: &[(u32, Value)],
    interner: &'a Interner,
) -> Result<Vec<(u32, &'a str)>> {
    let mut names = Vec::with_capacity(vars.len());
    for &(raw_id, _) in vars {
        let id = Id::from_raw(raw_id).ok_or(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
            field: "vars",
        }))?;
        let name = interner
            .resolve(id)
            .ok_or(SaveError::MissingVariableName { id })?;
        names.push((raw_id, name));
    }
    names.sort_by_key(|(raw_id, _)| *raw_id);
    Ok(names)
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

fn write_names_array(w: &mut JsonWriter, names: &[(u32, &str)]) {
    w.push_char('[');
    for (i, &(raw_id, name)) in names.iter().enumerate() {
        if i > 0 {
            w.push_char(',');
        }
        w.push_char('[');
        w.write_u32(raw_id);
        w.push_char(',');
        w.write_str(name);
        w.push_char(']');
    }
    w.push_char(']');
}

fn write_vars_array(w: &mut JsonWriter, vars: &[(u32, Value)]) {
    w.push_char('[');
    for (i, (raw_id, value)) in vars.iter().enumerate() {
        if i > 0 {
            w.push_char(',');
        }
        w.push_char('[');
        w.write_u32(*raw_id);
        w.push_char(',');
        write_typed_value(w, value);
        w.push_char(']');
    }
    w.push_char(']');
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

fn write_typed_value(w: &mut JsonWriter, value: &Value) {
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
            w.push_raw(r#"{"t":"id","v":"#);
            w.write_u32(id.raw());
            w.push_char('}');
        }
    }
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
    let JsonValue::Array(items) = take_field(obj, field)? else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field,
            expected: "array",
            found: "non-array",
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

fn take_seen_pairs(
    obj: &mut BTreeMap<String, JsonValue>,
    field: &'static str,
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
        match item {
            JsonValue::Array(pair) => {
                if pair.len() != 2 {
                    return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
                        field,
                        reason: "seen anchor entry must be a [program, anchor] pair",
                    }));
                }
                let prog = parse_u32_value(&pair[0], field)?;
                let anchor = parse_u32_value(&pair[1], field)?;
                out.push((prog, anchor));
            }
            // Legacy v1 flat anchor list compatibility: default program scope to 1.
            JsonValue::Int(_) => {
                let anchor = parse_u32_value(&item, field)?;
                out.push((1, anchor));
            }
            other => {
                return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                    field,
                    expected: "[program, anchor] pair or u32",
                    found: other.type_name(),
                }));
            }
        }
    }
    Ok(out)
}

fn take_names_table(obj: &mut BTreeMap<String, JsonValue>) -> Result<BTreeMap<u32, String>> {
    let val = take_field(obj, "names")?;
    let JsonValue::Array(entries) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "names",
            expected: "array",
            found: val.type_name(),
        }));
    };

    let mut id_to_name = BTreeMap::new();
    let mut seen_names = BTreeSet::new();

    for entry in entries {
        let JsonValue::Array(pair) = entry else {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field: "names",
                expected: "[u32, string] pair",
                found: entry.type_name(),
            }));
        };
        if pair.len() != 2 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
                field: "names",
                reason: "each names entry must be a 2-element [raw_id, name] array",
            }));
        }
        let mut iter = pair.into_iter();
        let id_val = iter.next().expect("checked len 2");
        let name_val = iter.next().expect("checked len 2");

        let raw_id = parse_u32_value(&id_val, "names")?;
        if raw_id == 0 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "names",
            }));
        }
        let JsonValue::Str(name) = name_val else {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field: "names",
                expected: "string",
                found: name_val.type_name(),
            }));
        };

        if !seen_names.insert(name.clone()) {
            return Err(SaveError::Schema(SchemaErrorKind::DuplicateName { name }));
        }
        if id_to_name.insert(raw_id, name).is_some() {
            return Err(SaveError::Schema(SchemaErrorKind::DuplicateNameId {
                raw_id,
            }));
        }
    }

    Ok(id_to_name)
}

fn take_named_vars(
    obj: &mut BTreeMap<String, JsonValue>,
    names_map: &BTreeMap<u32, String>,
) -> Result<Vec<(String, Value)>> {
    let val = take_field(obj, "vars")?;
    let JsonValue::Array(entries) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "vars",
            expected: "array",
            found: val.type_name(),
        }));
    };

    let mut seen_ids = BTreeSet::new();
    let mut out = Vec::with_capacity(entries.len());

    for entry in entries {
        let JsonValue::Array(pair) = entry else {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field: "vars",
                expected: "[u32, typed_value] pair",
                found: entry.type_name(),
            }));
        };
        if pair.len() != 2 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
                field: "vars",
                reason: "each vars entry must be a 2-element [raw_id, value] array",
            }));
        }
        let mut iter = pair.into_iter();
        let id_val = iter.next().expect("checked len 2");
        let value_json = iter.next().expect("checked len 2");

        let raw_id = parse_u32_value(&id_val, "vars")?;
        if raw_id == 0 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "vars",
            }));
        }
        if !seen_ids.insert(raw_id) {
            return Err(SaveError::Schema(SchemaErrorKind::DuplicateVarId {
                raw_id,
            }));
        }
        let name = names_map.get(&raw_id).ok_or(SaveError::Schema(
            SchemaErrorKind::MissingNameForVar { raw_id },
        ))?;

        let value = decode_typed_value(value_json)?;
        out.push((name.clone(), value));
    }

    Ok(out)
}

fn decode_typed_value(json: JsonValue) -> Result<Value> {
    let mut obj = expect_object(json, "vars.value")?;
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
            let raw = parse_u32_value(&v, "vars.value.v")?;
            let id = vn_core::Id::from_raw(raw).ok_or(SaveError::Schema(
                SchemaErrorKind::InvalidValue {
                    field: "vars.value.v",
                    reason: "id value cannot be 0 (Id::INVALID)",
                },
            ))?;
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

fn write_stage_snapshot(w: &mut JsonWriter, stage: &StageStateSnapshot) {
    w.push_char('{');
    w.write_key("background", false);
    w.write_u32(stage.background);
    w.write_key("actors", true);
    w.push_char('[');
    for (i, a) in stage.actors.iter().enumerate() {
        if i > 0 {
            w.push_char(',');
        }
        w.push_char('[');
        w.write_u32(a.actor);
        w.push_char(',');
        w.write_u32(a.asset);
        w.push_char(',');
        w.write_i64_str(i64::from(a.layer));
        w.push_char(',');
        w.write_i64_str(i64::from(a.x));
        w.push_char(',');
        w.write_i64_str(i64::from(a.y));
        w.push_char(']');
    }
    w.push_char(']');
    w.write_key("audio", true);
    write_u32_pair_array(w, &stage.audio);
    w.push_char('}');
}

fn take_optional_stage(obj: &mut BTreeMap<String, JsonValue>) -> Result<StageStateSnapshot> {
    let Some(val) = obj.remove("stage") else {
        return Ok(StageStateSnapshot::default());
    };
    let mut map = match val {
        JsonValue::Object(m) => m,
        other => {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field: "stage",
                expected: "object",
                found: other.type_name(),
            }));
        }
    };
    let background = take_u32(&mut map, "background")?;
    let actors_val = take_field(&mut map, "actors")?;
    let actors_arr = match actors_val {
        JsonValue::Array(arr) => arr,
        other => {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field: "actors",
                expected: "array",
                found: other.type_name(),
            }));
        }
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
                JsonValue::Str(s) => s.parse::<i32>().map_err(|_| {
                    SaveError::Schema(SchemaErrorKind::IntegerOverflow { field: "actors" })
                }),
                other => Err(SaveError::Schema(SchemaErrorKind::WrongType {
                    field: "actors",
                    expected: "i32 string",
                    found: other.type_name(),
                })),
            }
        };
        actors.push(StageActorSnapshot {
            actor: parse_u32_value(&items[0], "actors")?,
            asset: parse_u32_value(&items[1], "actors")?,
            layer: parse_i32(&items[2])?,
            x: parse_i32(&items[3])?,
            y: parse_i32(&items[4])?,
        });
    }
    let audio = take_seen_pairs(&mut map, "audio")?;
    reject_unknown_fields(&map)?;
    Ok(StageStateSnapshot {
        background,
        actors,
        audio,
    })
}
