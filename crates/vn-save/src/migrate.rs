//! Versioned, pure, step-by-step payload migration framework.
//!
//! Migrations transform a parsed [`JsonValue`] one version at a time
//! (`v(n) -> v(n+1) -> ... -> CURRENT_FORMAT_VERSION`). Each step is a pure
//! function, total over its input domain, and separately testable.

use std::collections::{BTreeMap, BTreeSet};

use crate::envelope::{SaveKind, CURRENT_FORMAT_VERSION};
use crate::error::{Result, SaveError, SchemaErrorKind};
use crate::json::JsonValue;

/// A pure migration step transforming a parsed payload from `v(n)` to `v(n+1)`.
pub type MigrationFn = fn(JsonValue) -> Result<JsonValue>;

/// Registry of sequential payload migration steps (`v(n) -> v(n+1)`).
///
/// Production code uses [`MigrationChain::standard`], which registers the real
/// `v1 -> v2` run and profile migrations for [`CURRENT_FORMAT_VERSION`] (`2`).
#[derive(Debug, Clone, Default)]
pub struct MigrationChain {
    steps: BTreeMap<(SaveKind, u32), MigrationFn>,
}

impl MigrationChain {
    /// Returns the standard production migration chain for [`CURRENT_FORMAT_VERSION`].
    #[must_use]
    pub fn standard() -> Self {
        let mut chain = Self::default();
        let _ = chain.register(SaveKind::Run, 1, migrate_run_v1_to_v2);
        let _ = chain.register(SaveKind::Profile, 1, migrate_profile_v1_to_v2);
        chain
    }

    /// Registers a migration step from `from_version` to `from_version + 1` for `kind`.
    ///
    /// Returns an error if `from_version >= CURRENT_FORMAT_VERSION`.
    pub fn register(
        &mut self,
        kind: SaveKind,
        from_version: u32,
        migrate: MigrationFn,
    ) -> Result<()> {
        if from_version >= CURRENT_FORMAT_VERSION {
            return Err(SaveError::UnsupportedVersion {
                version: from_version,
                current: CURRENT_FORMAT_VERSION,
            });
        }
        self.steps.insert((kind, from_version), migrate);
        Ok(())
    }

    /// Returns `true` if `version` is [`CURRENT_FORMAT_VERSION`] or has a complete
    /// step-by-step migration chain to [`CURRENT_FORMAT_VERSION`].
    #[must_use]
    pub fn can_migrate(&self, kind: SaveKind, version: u32) -> bool {
        if version == CURRENT_FORMAT_VERSION {
            return true;
        }
        if version > CURRENT_FORMAT_VERSION {
            return false;
        }
        (version..CURRENT_FORMAT_VERSION).all(|v| self.steps.contains_key(&(kind, v)))
    }

    /// Runs registered migration steps sequentially from `start_version` up to
    /// [`CURRENT_FORMAT_VERSION`].
    ///
    /// Rejects future versions (`start_version > CURRENT_FORMAT_VERSION`) and
    /// any version without a complete chain with [`SaveError::UnsupportedVersion`].
    pub fn migrate_to_current(
        &self,
        kind: SaveKind,
        start_version: u32,
        mut payload: JsonValue,
    ) -> Result<JsonValue> {
        if start_version == CURRENT_FORMAT_VERSION {
            return Ok(payload);
        }
        if !self.can_migrate(kind, start_version) {
            return Err(SaveError::UnsupportedVersion {
                version: start_version,
                current: CURRENT_FORMAT_VERSION,
            });
        }

        for from_version in start_version..CURRENT_FORMAT_VERSION {
            let to_version = from_version + 1;
            let step =
                *self
                    .steps
                    .get(&(kind, from_version))
                    .ok_or(SaveError::UnsupportedVersion {
                        version: from_version,
                        current: CURRENT_FORMAT_VERSION,
                    })?;

            payload = step(payload).map_err(|err| SaveError::MigrationFailed {
                from_version,
                to_version,
                source: Box::new(err),
            })?;

            // Verify the step actually updated the payload's version field.
            let actual_version = match &payload {
                JsonValue::Object(map) => match map.get("version") {
                    Some(JsonValue::Int(v)) => u32::try_from(*v).ok(),
                    _ => None,
                },
                _ => None,
            };
            if actual_version != Some(to_version) {
                return Err(SaveError::MigrationFailed {
                    from_version,
                    to_version,
                    source: Box::new(SaveError::Schema(SchemaErrorKind::InvalidValue {
                        field: "version",
                        reason: "migration step did not advance payload version",
                    })),
                });
            }
        }

        Ok(payload)
    }
}

/// Pure `v1 -> v2` migration for run saves.
///
/// Transforms:
/// - `names`: `[[raw_id, "name"], ...]` -> flat `["name0", ...]`
/// - `vars`: `[[raw_id, val], ...]` -> `[[name_idx, val], ...]` with `Value::Id` remapped to `names` indices
/// - `call_stack`: `[return_node, ...]` -> `[{"return_node": node, "locals": []}, ...]`
/// - `ended`: optional in v1 -> explicit boolean (default `false`)
/// - `clues`: absent in v1 -> `[]`
/// - `stage` (optional): raw IDs -> `names` indices (`background: 0` -> `null`)
/// - `version`: `1` -> `2`
pub fn migrate_run_v1_to_v2(payload: JsonValue) -> Result<JsonValue> {
    let mut map = expect_object(payload, "root")?;

    if map.contains_key("clues") {
        return Err(SaveError::Schema(SchemaErrorKind::UnknownField {
            field: "clues".to_string(),
        }));
    }

    let names_val =
        map.remove("names")
            .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
                field: "names",
            }))?;
    let v1_names = parse_v1_names_table(names_val)?;
    let mut table = V1NameTableBuilder::from_v1_names(&v1_names);

    // Migrate `vars`.
    let vars_val = map
        .remove("vars")
        .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
            field: "vars",
        }))?;
    let v2_vars = migrate_v1_vars(vars_val, &v1_names, &mut table)?;

    // Migrate `call_stack`: v1 `[u32, ...]` -> v2 `[{"return_node": u32, "locals": []}, ...]`.
    let call_stack_val =
        map.remove("call_stack")
            .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
                field: "call_stack",
            }))?;
    let v2_call_stack = migrate_v1_call_stack(call_stack_val)?;

    // Ensure `ended` is an explicit bool in v2.
    let ended = match map.remove("ended") {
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

    // Migrate optional `stage`.
    if let Some(stage_val) = map.remove("stage") {
        let v2_stage = migrate_v1_stage(stage_val, &v1_names, &mut table)?;
        map.insert("stage".to_string(), v2_stage);
    }

    map.insert("version".to_string(), JsonValue::Int(2));
    map.insert("call_stack".to_string(), JsonValue::Array(v2_call_stack));
    map.insert("ended".to_string(), JsonValue::Bool(ended));
    map.insert(
        "names".to_string(),
        JsonValue::Array(table.into_json_names()),
    );
    map.insert("vars".to_string(), JsonValue::Array(v2_vars));
    map.insert("clues".to_string(), JsonValue::Array(Vec::new()));

    Ok(JsonValue::Object(map))
}

/// Pure `v1 -> v2` migration for persistent profile saves.
///
/// Transforms:
/// - `names`: `[[raw_id, "name"], ...]` -> flat `["name0", ...]`
/// - `vars`: `[[raw_id, val], ...]` -> `[[name_idx, val], ...]` with `Value::Id` remapped to `names` indices
/// - `seen`: legacy `[anchor, ...]` or `[[prog, anchor], ...]` -> `[[prog_idx, anchor_idx], ...]`
/// - `version`: `1` -> `2`
pub fn migrate_profile_v1_to_v2(payload: JsonValue) -> Result<JsonValue> {
    let mut map = expect_object(payload, "root")?;

    let names_val =
        map.remove("names")
            .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
                field: "names",
            }))?;
    let v1_names = parse_v1_names_table(names_val)?;
    let mut table = V1NameTableBuilder::from_v1_names(&v1_names);

    let vars_val = map
        .remove("vars")
        .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
            field: "vars",
        }))?;
    let v2_vars = migrate_v1_vars(vars_val, &v1_names, &mut table)?;

    let seen_val = map
        .remove("seen")
        .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
            field: "seen",
        }))?;
    let v2_seen = migrate_v1_seen(seen_val, &v1_names, &mut table)?;

    map.insert("version".to_string(), JsonValue::Int(2));
    map.insert(
        "names".to_string(),
        JsonValue::Array(table.into_json_names()),
    );
    map.insert("vars".to_string(), JsonValue::Array(v2_vars));
    map.insert("seen".to_string(), JsonValue::Array(v2_seen));

    Ok(JsonValue::Object(map))
}

struct V1NameTableBuilder {
    names: Vec<String>,
    lookup: BTreeMap<String, u32>,
}

impl V1NameTableBuilder {
    fn from_v1_names(v1_names: &BTreeMap<u32, String>) -> Self {
        // Seed deterministically in sorted name order.
        let mut sorted: Vec<String> = v1_names.values().cloned().collect();
        sorted.sort();
        let mut lookup = BTreeMap::new();
        for (idx, name) in sorted.iter().enumerate() {
            lookup.insert(name.clone(), idx as u32);
        }
        Self {
            names: sorted,
            lookup,
        }
    }

    fn intern_name(&mut self, name: &str) -> u32 {
        if let Some(&idx) = self.lookup.get(name) {
            return idx;
        }
        let idx = self.names.len() as u32;
        self.names.push(name.to_string());
        self.lookup.insert(name.to_string(), idx);
        idx
    }

    fn intern_v1_raw_id(
        &mut self,
        raw_id: u32,
        v1_names: &BTreeMap<u32, String>,
        field: &'static str,
    ) -> Result<u32> {
        if raw_id == 0 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId { field }));
        }
        if let Some(name) = v1_names.get(&raw_id) {
            return Ok(self.intern_name(name));
        }
        // Raw ID had no entry in v1's variable-only `names` table; assign a
        // deterministic, collision-free synthetic name.
        let mut candidate = format!("__v1_id_{raw_id}");
        let mut suffix = 0u32;
        while self.lookup.contains_key(&candidate) && v1_names.values().any(|n| n == &candidate) {
            suffix = suffix.saturating_add(1);
            candidate = format!("__v1_id_{raw_id}_{suffix}");
        }
        Ok(self.intern_name(&candidate))
    }

    fn into_json_names(self) -> Vec<JsonValue> {
        self.names.into_iter().map(JsonValue::Str).collect()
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

fn parse_v1_names_table(val: JsonValue) -> Result<BTreeMap<u32, String>> {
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

fn migrate_v1_vars(
    val: JsonValue,
    v1_names: &BTreeMap<u32, String>,
    table: &mut V1NameTableBuilder,
) -> Result<Vec<JsonValue>> {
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
        let name =
            v1_names
                .get(&raw_id)
                .ok_or(SaveError::Schema(SchemaErrorKind::MissingNameForVar {
                    raw_id,
                }))?;
        let key_idx = table.intern_name(name);
        let migrated_value = migrate_v1_typed_value(value_json, v1_names, table)?;
        out.push(JsonValue::Array(vec![
            JsonValue::Int(i64::from(key_idx)),
            migrated_value,
        ]));
    }

    Ok(out)
}

fn migrate_v1_typed_value(
    val: JsonValue,
    v1_names: &BTreeMap<u32, String>,
    table: &mut V1NameTableBuilder,
) -> Result<JsonValue> {
    let mut obj = expect_object(val, "vars.value")?;
    let is_id = matches!(obj.get("t"), Some(JsonValue::Str(s)) if s == "id");
    if is_id {
        let v = obj
            .remove("v")
            .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
                field: "vars.value.v",
            }))?;
        let raw_id = parse_u32_value(&v, "vars.value.v")?;
        let idx = table.intern_v1_raw_id(raw_id, v1_names, "vars.value.v")?;
        obj.insert("v".to_string(), JsonValue::Int(i64::from(idx)));
    }
    Ok(JsonValue::Object(obj))
}

fn migrate_v1_call_stack(val: JsonValue) -> Result<Vec<JsonValue>> {
    let JsonValue::Array(items) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "call_stack",
            expected: "array",
            found: val.type_name(),
        }));
    };

    let mut frames = Vec::with_capacity(items.len());
    for item in items {
        let node = parse_u32_value(&item, "call_stack")?;
        if node == 0 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidZeroId {
                field: "call_stack",
            }));
        }
        let mut frame = BTreeMap::new();
        frame.insert("return_node".to_string(), JsonValue::Int(i64::from(node)));
        frame.insert("locals".to_string(), JsonValue::Array(Vec::new()));
        frames.push(JsonValue::Object(frame));
    }
    Ok(frames)
}

fn migrate_v1_stage(
    val: JsonValue,
    v1_names: &BTreeMap<u32, String>,
    table: &mut V1NameTableBuilder,
) -> Result<JsonValue> {
    let mut obj = expect_object(val, "stage")?;

    let bg_val =
        obj.remove("background")
            .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
                field: "background",
            }))?;
    let bg_raw = parse_u32_value(&bg_val, "background")?;
    let bg_json = if bg_raw == 0 {
        JsonValue::Null
    } else {
        let idx = table.intern_v1_raw_id(bg_raw, v1_names, "stage.background")?;
        JsonValue::Int(i64::from(idx))
    };
    obj.insert("background".to_string(), bg_json);

    let actors_val =
        obj.remove("actors")
            .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
                field: "actors",
            }))?;
    let JsonValue::Array(actors_arr) = actors_val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "actors",
            expected: "array",
            found: actors_val.type_name(),
        }));
    };
    let mut v2_actors = Vec::with_capacity(actors_arr.len());
    for entry in actors_arr {
        let JsonValue::Array(mut items) = entry else {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field: "actors",
                expected: "5-element actor array",
                found: entry.type_name(),
            }));
        };
        if items.len() != 5 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
                field: "actors",
                reason: "each actor entry must have 5 elements",
            }));
        }
        let actor_raw = parse_u32_value(&items[0], "actors")?;
        let asset_raw = parse_u32_value(&items[1], "actors")?;
        let actor_idx = table.intern_v1_raw_id(actor_raw, v1_names, "stage.actors")?;
        let asset_idx = table.intern_v1_raw_id(asset_raw, v1_names, "stage.actors")?;
        items[0] = JsonValue::Int(i64::from(actor_idx));
        items[1] = JsonValue::Int(i64::from(asset_idx));
        v2_actors.push(JsonValue::Array(items));
    }
    obj.insert("actors".to_string(), JsonValue::Array(v2_actors));

    let audio_val =
        obj.remove("audio")
            .ok_or(SaveError::Schema(SchemaErrorKind::MissingField {
                field: "audio",
            }))?;
    let JsonValue::Array(audio_arr) = audio_val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "audio",
            expected: "array",
            found: audio_val.type_name(),
        }));
    };
    let mut v2_audio = Vec::with_capacity(audio_arr.len());
    for entry in audio_arr {
        let JsonValue::Array(pair) = entry else {
            return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                field: "audio",
                expected: "[channel, cue] pair",
                found: entry.type_name(),
            }));
        };
        if pair.len() != 2 {
            return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
                field: "audio",
                reason: "audio entry must be a [channel, cue] pair",
            }));
        }
        let ch_raw = parse_u32_value(&pair[0], "audio")?;
        let cue_raw = parse_u32_value(&pair[1], "audio")?;
        let ch_idx = table.intern_v1_raw_id(ch_raw, v1_names, "stage.audio")?;
        let cue_idx = table.intern_v1_raw_id(cue_raw, v1_names, "stage.audio")?;
        v2_audio.push(JsonValue::Array(vec![
            JsonValue::Int(i64::from(ch_idx)),
            JsonValue::Int(i64::from(cue_idx)),
        ]));
    }
    obj.insert("audio".to_string(), JsonValue::Array(v2_audio));

    Ok(JsonValue::Object(obj))
}

fn migrate_v1_seen(
    val: JsonValue,
    v1_names: &BTreeMap<u32, String>,
    table: &mut V1NameTableBuilder,
) -> Result<Vec<JsonValue>> {
    let JsonValue::Array(items) = val else {
        return Err(SaveError::Schema(SchemaErrorKind::WrongType {
            field: "seen",
            expected: "array",
            found: val.type_name(),
        }));
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let (prog_raw, anchor_raw) = match item {
            JsonValue::Array(pair) => {
                if pair.len() != 2 {
                    return Err(SaveError::Schema(SchemaErrorKind::InvalidValue {
                        field: "seen",
                        reason: "seen anchor entry must be a [program, anchor] pair",
                    }));
                }
                (
                    parse_u32_value(&pair[0], "seen")?,
                    parse_u32_value(&pair[1], "seen")?,
                )
            }
            // Legacy v1 flat anchor list compatibility: default program scope to 1.
            JsonValue::Int(_) => (1, parse_u32_value(&item, "seen")?),
            other => {
                return Err(SaveError::Schema(SchemaErrorKind::WrongType {
                    field: "seen",
                    expected: "[program, anchor] pair or u32",
                    found: other.type_name(),
                }));
            }
        };
        let prog_idx = table.intern_v1_raw_id(prog_raw, v1_names, "seen")?;
        let anchor_idx = table.intern_v1_raw_id(anchor_raw, v1_names, "seen")?;
        out.push(JsonValue::Array(vec![
            JsonValue::Int(i64::from(prog_idx)),
            JsonValue::Int(i64::from(anchor_idx)),
        ]));
    }
    Ok(out)
}
