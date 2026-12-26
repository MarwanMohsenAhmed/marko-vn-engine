//! Headless deterministic playthrough runner executing JSON scripts against a real
//! [`vn_runtime::Engine`].

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use vn_core::{Id, Interner};
use vn_runtime::host::builtin;
use vn_runtime::{
    Engine, EngineCommand, EngineConfig, EngineEvent, EngineOutput, HostHandler, HostRegistry,
    MinigameRegistry, Mode,
};
use vn_save::SaveStore;
use vn_sim::{Grant, TradeKind, TradeLine};
use vn_story::FrameKind;

use crate::assets::write_atomic_bytes;
use crate::compile::{compile_project, CompiledProject};
use crate::diagnostic::{code, Diagnostic, Diagnostics};
use crate::error::ToolError;
use crate::json::{
    check_known_fields, parse_json_bytes, write_json_hash, write_json_str, JsonNumber, JsonValue,
    SourcePos, SpannedEntry, SpannedJson,
};
use crate::schema::{parse_single_grant, BuiltinEffectSpec, RawGrant};

static TEMP_STORE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// RAII temporary directory cleaned up when a playthrough run finishes.
struct TempSaveDir {
    path: PathBuf,
}

impl TempSaveDir {
    fn create() -> Result<Self, ToolError> {
        let pid = std::process::id();
        let seq = TEMP_STORE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("vn-tools-play-save-{pid}-{seq}"));
        if path.exists() {
            let _ = fs::remove_dir_all(&path);
        }
        fs::create_dir_all(&path).map_err(|source| ToolError::Io {
            path: path.clone(),
            operation: "create_temp_save_dir",
            source,
        })?;
        Ok(Self { path })
    }
}

impl Drop for TempSaveDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Optional test/editor configuration for [`run_playthrough_with_options`].
#[derive(Default)]
pub struct PlayOptions {
    /// Custom host handlers keyed by logical host effect name.
    custom_handlers: BTreeMap<String, Box<dyn HostHandler>>,
    /// When `true`, skip `expect.state_hash` mismatch failures and atomically rewrite
    /// `expect.state_hash` values in the script JSON if all other expectations pass.
    update_hashes: bool,
}

impl PlayOptions {
    /// Creates empty [`PlayOptions`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a custom [`HostHandler`] for a non-built-in effect declared in `project.json`.
    pub fn register_handler<H: HostHandler + 'static>(
        &mut self,
        effect_name: impl Into<String>,
        handler: H,
    ) -> &mut Self {
        self.custom_handlers
            .insert(effect_name.into(), Box::new(handler));
        self
    }

    /// Enables or disables `--update-hashes` mode.
    ///
    /// In update-hashes mode, all non-hash expectations (`mode`, `frame_kind`, `frame_node`,
    /// `events`) are still strictly enforced; if every step succeeds, existing
    /// `expect.state_hash` entries in the script JSON are updated atomically on disk.
    pub fn with_update_hashes(&mut self, update: bool) -> &mut Self {
        self.update_hashes = update;
        self
    }
}

/// Summary of a single executed playthrough step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceStep {
    /// 0-based step index in the playthrough script.
    pub index: usize,
    /// Canonical command name executed.
    pub command: String,
    /// Active engine mode after the step (`"story"`, `"screen:<id>"`, or `"minigame:<id>"`).
    pub mode: String,
    /// Resting frame kind (`"none"`, `"say"`, `"menu"`, `"screen"`, `"minigame_request"`, `"end"`).
    pub frame_kind: String,
    /// Resting frame node ID, if any.
    pub frame_node: Option<String>,
    /// Ordered event kind names emitted during this step.
    pub events: Vec<String>,
    /// Deterministic 64-bit `GameState` hash after this step.
    pub state_hash: u64,
}

/// Complete structured trace produced by a deterministic playthrough run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayTrace {
    /// Game identifier from the compiled project.
    pub game_id: String,
    /// Initial RNG seed from the playthrough script.
    pub seed: u64,
    /// Ordered per-step execution summaries.
    pub steps: Vec<TraceStep>,
    /// Final 64-bit `GameState` hash after all steps completed.
    pub final_state_hash: u64,
}

impl PlayTrace {
    /// Serializes this trace to deterministic compact UTF-8 JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push('{');
        out.push_str("\"game_id\":");
        write_json_str(&mut out, &self.game_id);
        out.push_str(",\"seed\":");
        out.push_str(&self.seed.to_string());
        out.push_str(",\"final_state_hash\":");
        write_json_hash(&mut out, self.final_state_hash);
        out.push_str(",\"steps\":[");
        for (i, s) in self.steps.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('{');
            out.push_str("\"index\":");
            out.push_str(&s.index.to_string());
            out.push_str(",\"command\":");
            write_json_str(&mut out, &s.command);
            out.push_str(",\"mode\":");
            write_json_str(&mut out, &s.mode);
            out.push_str(",\"frame_kind\":");
            write_json_str(&mut out, &s.frame_kind);
            out.push_str(",\"frame_node\":");
            match &s.frame_node {
                Some(n) => write_json_str(&mut out, n),
                None => out.push_str("null"),
            }
            out.push_str(",\"events\":[");
            for (j, e) in s.events.iter().enumerate() {
                if j > 0 {
                    out.push(',');
                }
                write_json_str(&mut out, e);
            }
            out.push_str("],\"state_hash\":");
            write_json_hash(&mut out, s.state_hash);
            out.push('}');
        }
        out.push_str("]}");
        out
    }
}

/// Compiles `project_dir` and executes the playthrough script at `script_path`.
pub fn run_playthrough(project_dir: &Path, script_path: &Path) -> Result<PlayTrace, ToolError> {
    let compiled = compile_project(project_dir).map_err(ToolError::Diagnostics)?;
    run_playthrough_compiled(&compiled, script_path, PlayOptions::new())
}

/// Compiles `project_dir`, executes `script_path` verifying all non-hash expectations, and
/// atomically updates stale `expect.state_hash` values in `script_path` on success.
pub fn run_playthrough_update_hashes(
    project_dir: &Path,
    script_path: &Path,
) -> Result<PlayTrace, ToolError> {
    let compiled = compile_project(project_dir).map_err(ToolError::Diagnostics)?;
    let mut opts = PlayOptions::new();
    opts.with_update_hashes(true);
    run_playthrough_compiled(&compiled, script_path, opts)
}

/// Compiles `project_dir` and executes `script_path` with caller-supplied [`PlayOptions`].
pub fn run_playthrough_with_options(
    project_dir: &Path,
    script_path: &Path,
    options: PlayOptions,
) -> Result<PlayTrace, ToolError> {
    let compiled = compile_project(project_dir).map_err(ToolError::Diagnostics)?;
    run_playthrough_compiled(&compiled, script_path, options)
}

/// Builds a [`HostRegistry`] populated with all built-in `required_effects` bindings
/// declared on `compiled`. Canonical `std.*` effects are auto-registered by
/// [`vn_runtime::Engine::new`].
#[must_use]
pub fn build_builtin_host_registry(compiled: &CompiledProject) -> HostRegistry {
    let mut host_registry = HostRegistry::new();
    let interner = &compiled.interner;
    for decl in &compiled.effect_declarations {
        if let (Some(effect_id), Some(spec)) = (interner.get(&decl.id), &decl.builtin) {
            register_builtin(&mut host_registry, effect_id, spec, interner);
        }
    }
    host_registry
}

/// Executes a playthrough script JSON file against an already-compiled [`CompiledProject`].
pub fn run_playthrough_compiled(
    compiled: &CompiledProject,
    script_path: &Path,
    options: PlayOptions,
) -> Result<PlayTrace, ToolError> {
    let update_hashes = options.update_hashes;
    let script_label = script_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("playthrough.json")
        .to_string();
    let raw_bytes = fs::read(script_path).map_err(|source| ToolError::Io {
        path: script_path.to_path_buf(),
        operation: "read_playthrough_script",
        source,
    })?;
    let mut json = parse_json_bytes(&script_label, &raw_bytes).map_err(|d| {
        let mut ds = Diagnostics::new();
        ds.push(d);
        ToolError::Diagnostics(ds)
    })?;
    let script = parse_script(&script_label, &json).map_err(ToolError::Diagnostics)?;
    let trace = execute_script(compiled, &script_label, &script, options)?;

    if update_hashes {
        let updated = apply_updated_hashes(&mut json, &trace);
        if updated {
            let mut rendered = String::new();
            write_pretty_json(&mut rendered, &json, 0);
            rendered.push('\n');
            write_atomic_bytes(script_path, rendered.as_bytes())?;
        }
    }

    Ok(trace)
}

/// Updates existing `steps[i].expect.state_hash` fields in `root` to match `trace`.
/// Returns `true` if at least one hash value was updated.
fn apply_updated_hashes(root: &mut SpannedJson, trace: &PlayTrace) -> bool {
    let JsonValue::Object(ref mut map) = root.value else {
        return false;
    };
    let Some(steps_entry) = map.get_mut("steps") else {
        return false;
    };
    let JsonValue::Array(ref mut steps_arr) = steps_entry.value.value else {
        return false;
    };

    let mut changed = false;
    for (idx, step_json) in steps_arr.iter_mut().enumerate() {
        let Some(trace_step) = trace.steps.get(idx) else {
            break;
        };
        let JsonValue::Object(ref mut step_obj) = step_json.value else {
            continue;
        };
        let Some(exp_entry) = step_obj.get_mut("expect") else {
            continue;
        };
        let JsonValue::Object(ref mut exp_obj) = exp_entry.value.value else {
            continue;
        };
        if let Some(hash_entry) = exp_obj.get_mut("state_hash") {
            let new_hex = format!("0x{:016x}", trace_step.state_hash);
            let same = matches!(&hash_entry.value.value, JsonValue::Str(s) if s == &new_hex);
            if !same {
                hash_entry.value.value = JsonValue::Str(new_hex);
                changed = true;
            }
        }
    }
    changed
}

fn write_pretty_json(out: &mut String, val: &SpannedJson, indent: usize) {
    match &val.value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::Number(n) => match n {
            JsonNumber::Int(i) => out.push_str(&i.to_string()),
            JsonNumber::UInt(u) => out.push_str(&u.to_string()),
            JsonNumber::Float(f) => out.push_str(&format!("{f:?}")),
        },
        JsonValue::Str(s) => write_json_str(out, s),
        JsonValue::Array(arr) => {
            if arr.is_empty() {
                out.push_str("[]");
                return;
            }
            let all_scalars = arr.iter().all(|v| {
                matches!(
                    v.value,
                    JsonValue::Null | JsonValue::Bool(_) | JsonValue::Number(_) | JsonValue::Str(_)
                )
            });
            if all_scalars {
                out.push('[');
                for (i, item) in arr.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_pretty_json(out, item, indent);
                }
                out.push(']');
                return;
            }
            out.push_str("[\n");
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                push_indent(out, indent + 2);
                write_pretty_json(out, item, indent + 2);
            }
            out.push('\n');
            push_indent(out, indent);
            out.push(']');
        }
        JsonValue::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (i, (k, entry)) in map.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                push_indent(out, indent + 2);
                write_json_str(out, k);
                out.push_str(": ");
                write_pretty_json(out, &entry.value, indent + 2);
            }
            out.push('\n');
            push_indent(out, indent);
            out.push('}');
        }
    }
}

fn push_indent(out: &mut String, spaces: usize) {
    for _ in 0..spaces {
        out.push(' ');
    }
}

// ---------------------------------------------------------------------------
// Script AST & parser
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct ScriptStep {
    pos: SourcePos,
    command: RawCommand,
    expect: Option<StepExpectation>,
}

#[derive(Debug, Clone)]
enum RawCommand {
    Continue,
    Choose {
        index: usize,
    },
    Travel {
        to: String,
    },
    Buy {
        shop: String,
        item: String,
        qty: u32,
    },
    Sell {
        shop: String,
        item: String,
        qty: u32,
    },
    Transact {
        shop: String,
        lines: Vec<(TradeKind, String, u32)>,
    },
    Grant {
        grants: Vec<RawGrant>,
    },
    RollLoot {
        table: String,
    },
    Restock {
        shop: String,
    },
    AdvanceQuest {
        quest: String,
        to_stage: String,
    },
    SetOutfit {
        actor: String,
        outfit: String,
    },
    SetPose {
        actor: String,
        pose: String,
    },
    OpenScreen {
        screen: String,
    },
    CloseScreen,
    Tick {
        dt_ms: u32,
    },
    Save {
        slot: u32,
    },
    Load {
        slot: u32,
    },
    Undo,
    Redo,
    NewGame {
        seed: u64,
    },
}

#[derive(Debug, Clone, Default)]
struct StepExpectation {
    mode: Option<String>,
    frame_kind: Option<String>,
    frame_node: Option<String>,
    events: Option<Vec<String>>,
    state_hash: Option<u64>,
}

#[derive(Debug, Clone)]
struct PlayScript {
    seed: u64,
    steps: Vec<ScriptStep>,
}

fn parse_script(file: &str, root: &SpannedJson) -> Result<PlayScript, Diagnostics> {
    let mut diags = Diagnostics::new();
    let Some(obj) = root.as_object() else {
        diags.push(Diagnostic::error(
            code::SCHEMA_TYPE_MISMATCH,
            file,
            root.pos.line,
            root.pos.column,
            "script",
            "expected top-level JSON object for playthrough script",
        ));
        return Err(diags);
    };
    check_known_fields(obj, &["seed", "steps"], file, "script", &mut diags);

    let seed = match obj.get("seed") {
        Some(e) => match e.value.decode_u64() {
            Ok(v) => v,
            Err(msg) => {
                diags.push(Diagnostic::error(
                    code::JSON_NUMBER_INVALID,
                    file,
                    e.value.pos.line,
                    e.value.pos.column,
                    "script.seed",
                    msg,
                ));
                0
            }
        },
        None => {
            diags.push(Diagnostic::error(
                code::SCHEMA_MISSING_FIELD,
                file,
                root.pos.line,
                root.pos.column,
                "script.seed",
                "missing required field `seed`",
            ));
            0
        }
    };

    let mut steps = Vec::new();
    match obj.get("steps") {
        Some(e) => {
            if let Some(arr) = e.value.as_array() {
                for (i, item) in arr.iter().enumerate() {
                    let sp = format!("script.steps[{i}]");
                    if let Some(step) = parse_step(file, &sp, item, &mut diags) {
                        steps.push(step);
                    }
                }
            } else {
                diags.push(Diagnostic::error(
                    code::SCHEMA_TYPE_MISMATCH,
                    file,
                    e.value.pos.line,
                    e.value.pos.column,
                    "script.steps",
                    "expected array for `steps`",
                ));
            }
        }
        None => {
            diags.push(Diagnostic::error(
                code::SCHEMA_MISSING_FIELD,
                file,
                root.pos.line,
                root.pos.column,
                "script.steps",
                "missing required field `steps`",
            ));
        }
    }

    diags.sort_deterministic();
    if diags.has_errors() {
        Err(diags)
    } else {
        Ok(PlayScript { seed, steps })
    }
}

fn req_str(
    obj: &BTreeMap<String, SpannedEntry>,
    key: &str,
    pos: SourcePos,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<String> {
    match obj.get(key) {
        Some(e) => match e.value.as_str() {
            Some(s) if !s.is_empty() => Some(s.to_string()),
            _ => {
                diags.push(Diagnostic::error(
                    code::SCHEMA_INVALID_VALUE,
                    file,
                    e.value.pos.line,
                    e.value.pos.column,
                    format!("{path}.{key}"),
                    format!("expected non-empty string for `{key}`"),
                ));
                None
            }
        },
        None => {
            diags.push(Diagnostic::error(
                code::SCHEMA_MISSING_FIELD,
                file,
                pos.line,
                pos.column,
                format!("{path}.{key}"),
                format!("missing required field `{key}`"),
            ));
            None
        }
    }
}

fn req_u32(
    obj: &BTreeMap<String, SpannedEntry>,
    key: &str,
    pos: SourcePos,
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) -> Option<u32> {
    match obj.get(key) {
        Some(e) => match e.value.decode_u32() {
            Ok(v) => Some(v),
            Err(msg) => {
                diags.push(Diagnostic::error(
                    code::JSON_NUMBER_INVALID,
                    file,
                    e.value.pos.line,
                    e.value.pos.column,
                    format!("{path}.{key}"),
                    msg,
                ));
                None
            }
        },
        None => {
            diags.push(Diagnostic::error(
                code::SCHEMA_MISSING_FIELD,
                file,
                pos.line,
                pos.column,
                format!("{path}.{key}"),
                format!("missing required field `{key}`"),
            ));
            None
        }
    }
}

fn parse_step(
    file: &str,
    path: &str,
    val: &SpannedJson,
    diags: &mut Diagnostics,
) -> Option<ScriptStep> {
    let Some(obj) = val.as_object() else {
        diags.push(Diagnostic::error(
            code::SCHEMA_TYPE_MISMATCH,
            file,
            val.pos.line,
            val.pos.column,
            path,
            "expected object for playthrough step",
        ));
        return None;
    };
    let cmd_name = req_str(obj, "command", val.pos, file, path, diags)?;

    let command = match cmd_name.as_str() {
        "continue" => {
            check_known_fields(obj, &["command", "expect"], file, path, diags);
            RawCommand::Continue
        }
        "choose" => {
            check_known_fields(obj, &["command", "index", "expect"], file, path, diags);
            let idx = req_u32(obj, "index", val.pos, file, path, diags)? as usize;
            RawCommand::Choose { index: idx }
        }
        "travel" => {
            check_known_fields(obj, &["command", "to", "expect"], file, path, diags);
            let to = req_str(obj, "to", val.pos, file, path, diags)?;
            RawCommand::Travel { to }
        }
        "buy" => {
            check_known_fields(
                obj,
                &["command", "shop", "item", "qty", "expect"],
                file,
                path,
                diags,
            );
            let shop = req_str(obj, "shop", val.pos, file, path, diags)?;
            let item = req_str(obj, "item", val.pos, file, path, diags)?;
            let qty = req_u32(obj, "qty", val.pos, file, path, diags)?;
            RawCommand::Buy { shop, item, qty }
        }
        "sell" => {
            check_known_fields(
                obj,
                &["command", "shop", "item", "qty", "expect"],
                file,
                path,
                diags,
            );
            let shop = req_str(obj, "shop", val.pos, file, path, diags)?;
            let item = req_str(obj, "item", val.pos, file, path, diags)?;
            let qty = req_u32(obj, "qty", val.pos, file, path, diags)?;
            RawCommand::Sell { shop, item, qty }
        }
        "transact" => {
            check_known_fields(
                obj,
                &["command", "shop", "lines", "expect"],
                file,
                path,
                diags,
            );
            let shop = req_str(obj, "shop", val.pos, file, path, diags)?;
            let mut lines = Vec::new();
            if let Some(le) = obj.get("lines") {
                if let Some(arr) = le.value.as_array() {
                    for (i, item) in arr.iter().enumerate() {
                        let lp = format!("{path}.lines[{i}]");
                        if let Some(lobj) = item.as_object() {
                            check_known_fields(lobj, &["kind", "item", "qty"], file, &lp, diags);
                            if let (Some(k), Some(it), Some(qty)) = (
                                req_str(lobj, "kind", item.pos, file, &lp, diags),
                                req_str(lobj, "item", item.pos, file, &lp, diags),
                                req_u32(lobj, "qty", item.pos, file, &lp, diags),
                            ) {
                                let tk = match k.as_str() {
                                    "buy" => TradeKind::Buy,
                                    "sell" => TradeKind::Sell,
                                    _ => {
                                        diags.push(Diagnostic::error(
                                            code::SCHEMA_INVALID_VALUE,
                                            file,
                                            item.pos.line,
                                            item.pos.column,
                                            format!("{lp}.kind"),
                                            format!("invalid trade kind `{k}`"),
                                        ));
                                        continue;
                                    }
                                };
                                lines.push((tk, it, qty));
                            }
                        }
                    }
                }
            } else {
                diags.push(Diagnostic::error(
                    code::SCHEMA_MISSING_FIELD,
                    file,
                    val.pos.line,
                    val.pos.column,
                    format!("{path}.lines"),
                    "missing required field `lines`",
                ));
            }
            RawCommand::Transact { shop, lines }
        }
        "grant" => {
            check_known_fields(obj, &["command", "grants", "expect"], file, path, diags);
            let mut grants = Vec::new();
            if let Some(ge) = obj.get("grants") {
                if let Some(arr) = ge.value.as_array() {
                    for (i, item) in arr.iter().enumerate() {
                        if let Some(g) =
                            parse_single_grant(item, file, &format!("{path}.grants[{i}]"), diags)
                        {
                            grants.push(g);
                        }
                    }
                }
            } else {
                diags.push(Diagnostic::error(
                    code::SCHEMA_MISSING_FIELD,
                    file,
                    val.pos.line,
                    val.pos.column,
                    format!("{path}.grants"),
                    "missing required field `grants`",
                ));
            }
            RawCommand::Grant { grants }
        }
        "roll_loot" => {
            check_known_fields(obj, &["command", "table", "expect"], file, path, diags);
            let table = req_str(obj, "table", val.pos, file, path, diags)?;
            RawCommand::RollLoot { table }
        }
        "restock" => {
            check_known_fields(obj, &["command", "shop", "expect"], file, path, diags);
            let shop = req_str(obj, "shop", val.pos, file, path, diags)?;
            RawCommand::Restock { shop }
        }
        "advance_quest" => {
            check_known_fields(
                obj,
                &["command", "quest", "to_stage", "expect"],
                file,
                path,
                diags,
            );
            let quest = req_str(obj, "quest", val.pos, file, path, diags)?;
            let to_stage = req_str(obj, "to_stage", val.pos, file, path, diags)?;
            RawCommand::AdvanceQuest { quest, to_stage }
        }
        "set_outfit" => {
            check_known_fields(
                obj,
                &["command", "actor", "outfit", "expect"],
                file,
                path,
                diags,
            );
            let actor = req_str(obj, "actor", val.pos, file, path, diags)?;
            let outfit = req_str(obj, "outfit", val.pos, file, path, diags)?;
            RawCommand::SetOutfit { actor, outfit }
        }
        "set_pose" => {
            check_known_fields(
                obj,
                &["command", "actor", "pose", "expect"],
                file,
                path,
                diags,
            );
            let actor = req_str(obj, "actor", val.pos, file, path, diags)?;
            let pose = req_str(obj, "pose", val.pos, file, path, diags)?;
            RawCommand::SetPose { actor, pose }
        }
        "open_screen" => {
            check_known_fields(obj, &["command", "screen", "expect"], file, path, diags);
            let screen = req_str(obj, "screen", val.pos, file, path, diags)?;
            RawCommand::OpenScreen { screen }
        }
        "close_screen" => {
            check_known_fields(obj, &["command", "expect"], file, path, diags);
            RawCommand::CloseScreen
        }
        "tick" => {
            check_known_fields(obj, &["command", "dt_ms", "expect"], file, path, diags);
            let dt_ms = req_u32(obj, "dt_ms", val.pos, file, path, diags)?;
            RawCommand::Tick { dt_ms }
        }
        "save" => {
            check_known_fields(obj, &["command", "slot", "expect"], file, path, diags);
            let slot = req_u32(obj, "slot", val.pos, file, path, diags)?;
            RawCommand::Save { slot }
        }
        "load" => {
            check_known_fields(obj, &["command", "slot", "expect"], file, path, diags);
            let slot = req_u32(obj, "slot", val.pos, file, path, diags)?;
            RawCommand::Load { slot }
        }
        "undo" => {
            check_known_fields(obj, &["command", "expect"], file, path, diags);
            RawCommand::Undo
        }
        "redo" => {
            check_known_fields(obj, &["command", "expect"], file, path, diags);
            RawCommand::Redo
        }
        "new_game" => {
            check_known_fields(obj, &["command", "seed", "expect"], file, path, diags);
            let seed = match obj.get("seed") {
                Some(e) => match e.value.decode_u64() {
                    Ok(v) => v,
                    Err(msg) => {
                        diags.push(Diagnostic::error(
                            code::JSON_NUMBER_INVALID,
                            file,
                            e.value.pos.line,
                            e.value.pos.column,
                            format!("{path}.seed"),
                            msg,
                        ));
                        return None;
                    }
                },
                None => {
                    diags.push(Diagnostic::error(
                        code::SCHEMA_MISSING_FIELD,
                        file,
                        val.pos.line,
                        val.pos.column,
                        format!("{path}.seed"),
                        "missing required field `seed`",
                    ));
                    return None;
                }
            };
            RawCommand::NewGame { seed }
        }
        _ => {
            diags.push(Diagnostic::error(
                code::SCHEMA_INVALID_VALUE,
                file,
                val.pos.line,
                val.pos.column,
                format!("{path}.command"),
                format!("unknown playthrough command `{cmd_name}`"),
            ));
            return None;
        }
    };

    let expect = if let Some(ee) = obj.get("expect") {
        if matches!(ee.value.value, JsonValue::Null) {
            None
        } else {
            parse_expectation(file, &format!("{path}.expect"), &ee.value, diags)
        }
    } else {
        None
    };

    Some(ScriptStep {
        pos: val.pos,
        command,
        expect,
    })
}

fn parse_expectation(
    file: &str,
    path: &str,
    val: &SpannedJson,
    diags: &mut Diagnostics,
) -> Option<StepExpectation> {
    let Some(obj) = val.as_object() else {
        diags.push(Diagnostic::error(
            code::SCHEMA_TYPE_MISMATCH,
            file,
            val.pos.line,
            val.pos.column,
            path,
            "expected object for `expect`",
        ));
        return None;
    };
    check_known_fields(
        obj,
        &["mode", "frame_kind", "frame_node", "events", "state_hash"],
        file,
        path,
        diags,
    );
    let mut exp = StepExpectation::default();
    if let Some(e) = obj.get("mode") {
        exp.mode = e.value.as_str().map(String::from);
    }
    if let Some(e) = obj.get("frame_kind") {
        exp.frame_kind = e.value.as_str().map(String::from);
    }
    if let Some(e) = obj.get("frame_node") {
        exp.frame_node = e.value.as_str().map(String::from);
    }
    if let Some(e) = obj.get("events") {
        if let Some(arr) = e.value.as_array() {
            let mut evs = Vec::new();
            for item in arr {
                if let Some(s) = item.as_str() {
                    evs.push(s.to_string());
                }
            }
            exp.events = Some(evs);
        }
    }
    if let Some(e) = obj.get("state_hash") {
        match e.value.decode_u64_or_hex() {
            Ok(h) => exp.state_hash = Some(h),
            Err(msg) => diags.push(Diagnostic::error(
                code::JSON_NUMBER_INVALID,
                file,
                e.value.pos.line,
                e.value.pos.column,
                format!("{path}.state_hash"),
                msg,
            )),
        }
    }
    Some(exp)
}

// ---------------------------------------------------------------------------
// Engine execution & host registry wiring
// ---------------------------------------------------------------------------

fn execute_script(
    compiled: &CompiledProject,
    script_file: &str,
    script: &PlayScript,
    mut options: PlayOptions,
) -> Result<PlayTrace, ToolError> {
    let interner = &compiled.interner;
    let mut host_registry = HostRegistry::new();
    let mut diags = Diagnostics::new();

    for decl in &compiled.effect_declarations {
        let Some(effect_id) = interner.get(&decl.id) else {
            continue;
        };
        if let Some(custom) = options.custom_handlers.remove(&decl.id) {
            if custom.arg_kind() != decl.arg_kind {
                diags.push(Diagnostic::error(
                    code::HOST_ARG_MISMATCH,
                    &decl.loc.file,
                    decl.loc.pos.line,
                    decl.loc.pos.column,
                    &decl.loc.path,
                    format!(
                        "custom handler for `{}` has arg_kind {:?}, expected {:?}",
                        decl.id,
                        custom.arg_kind(),
                        decl.arg_kind
                    ),
                ));
                continue;
            }
            let _ = host_registry.register(effect_id, BoxedHandler(custom));
        } else if let Some(ref spec) = decl.builtin {
            register_builtin(&mut host_registry, effect_id, spec, interner);
        } else if decl.id.starts_with("std.") {
            // Canonical `std.*` effects are auto-registered by `vn_runtime::Engine::new`.
        } else {
            diags.push(Diagnostic::error(
                code::PLAY_UNBOUND_HOST_EFFECT,
                &decl.loc.file,
                decl.loc.pos.line,
                decl.loc.pos.column,
                &decl.loc.path,
                format!(
                    "custom host effect `{}` has no built-in mapping and no handler supplied in PlayOptions",
                    decl.id
                ),
            ));
        }
    }

    if diags.has_errors() {
        diags.sort_deterministic();
        return Err(ToolError::Diagnostics(diags));
    }

    let temp_dir = TempSaveDir::create()?;
    let store = SaveStore::open(&temp_dir.path).map_err(|source| ToolError::Save { source })?;
    let bundle = compiled.to_content_bundle(host_registry, MinigameRegistry::new());
    let mut engine = Engine::with_save_store(bundle, EngineConfig::default(), script.seed, store)
        .map_err(|source| ToolError::Runtime {
        step: None,
        source: Box::new(source),
    })?;

    let mut trace_steps = Vec::with_capacity(script.steps.len());

    for (idx, step) in script.steps.iter().enumerate() {
        let cmd = resolve_command(&step.command, engine.interner(), script_file, idx, step.pos)?;
        let cmd_label = cmd.name().to_string();
        let output = engine.step(cmd).map_err(|source| ToolError::Runtime {
            step: Some(idx),
            source: Box::new(source),
        })?;
        let summary = summarize_step(idx, cmd_label, &output, engine.interner());

        if let Some(ref exp) = step.expect {
            verify_expectation(script_file, step.pos, &summary, exp, options.update_hashes)?;
        }

        trace_steps.push(summary);
    }

    let final_state_hash = engine.state_hash();
    Ok(PlayTrace {
        game_id: compiled.game_id.clone(),
        seed: script.seed,
        steps: trace_steps,
        final_state_hash,
    })
}

struct BoxedHandler(Box<dyn HostHandler>);

impl HostHandler for BoxedHandler {
    fn arg_kind(&self) -> vn_runtime::ArgKind {
        self.0.arg_kind()
    }

    fn execute(
        &self,
        ctx: &mut vn_runtime::HostContext<'_>,
        effect: Id,
        arg: Option<vn_core::Value>,
    ) -> Result<Vec<EngineEvent>, vn_runtime::RuntimeError> {
        self.0.execute(ctx, effect, arg)
    }

    fn execute_named(
        &self,
        ctx: &mut vn_runtime::HostContext<'_>,
        effect: Id,
        args: &BTreeMap<Id, vn_core::Value>,
    ) -> Result<Vec<EngineEvent>, vn_runtime::RuntimeError> {
        self.0.execute_named(ctx, effect, args)
    }
}

fn register_builtin(
    reg: &mut HostRegistry,
    effect_id: Id,
    spec: &BuiltinEffectSpec,
    interner: &Interner,
) {
    let id = |s: &str| interner.get(s).unwrap_or(Id::INVALID);
    match spec {
        BuiltinEffectSpec::GiveItem { item } => {
            let _ = reg.register(effect_id, builtin::give_item(id(item)));
        }
        BuiltinEffectSpec::GiveItemFixed { item, qty } => {
            let _ = reg.register(effect_id, builtin::give_item_fixed(id(item), *qty));
        }
        BuiltinEffectSpec::RemoveItem { item } => {
            let _ = reg.register(effect_id, builtin::remove_item(id(item)));
        }
        BuiltinEffectSpec::RemoveItemFixed { item, qty } => {
            let _ = reg.register(effect_id, builtin::remove_item_fixed(id(item), *qty));
        }
        BuiltinEffectSpec::AddCurrency { currency } => {
            let _ = reg.register(effect_id, builtin::add_currency(id(currency)));
        }
        BuiltinEffectSpec::AddCurrencyFixed { currency, amount } => {
            let _ = reg.register(
                effect_id,
                builtin::add_currency_fixed(id(currency), *amount),
            );
        }
        BuiltinEffectSpec::RemoveCurrency { currency } => {
            let _ = reg.register(effect_id, builtin::remove_currency(id(currency)));
        }
        BuiltinEffectSpec::RemoveCurrencyFixed { currency, amount } => {
            let _ = reg.register(
                effect_id,
                builtin::remove_currency_fixed(id(currency), *amount),
            );
        }
        BuiltinEffectSpec::SetActorStat { actor, stat } => {
            let _ = reg.register(effect_id, builtin::set_actor_stat(id(actor), id(stat)));
        }
        BuiltinEffectSpec::SetActorStatFixed { actor, stat, value } => {
            let _ = reg.register(
                effect_id,
                builtin::set_actor_stat_fixed(id(actor), id(stat), *value),
            );
        }
        BuiltinEffectSpec::AddActorStat { actor, stat } => {
            let _ = reg.register(effect_id, builtin::add_actor_stat(id(actor), id(stat)));
        }
        BuiltinEffectSpec::AddActorStatFixed { actor, stat, delta } => {
            let _ = reg.register(
                effect_id,
                builtin::add_actor_stat_fixed(id(actor), id(stat), *delta),
            );
        }
        BuiltinEffectSpec::SetOutfit { actor } => {
            let _ = reg.register(effect_id, builtin::set_outfit(id(actor)));
        }
        BuiltinEffectSpec::SetOutfitFixed { actor, outfit } => {
            let _ = reg.register(effect_id, builtin::set_outfit_fixed(id(actor), id(outfit)));
        }
        BuiltinEffectSpec::SetPose { actor } => {
            let _ = reg.register(effect_id, builtin::set_pose(id(actor)));
        }
        BuiltinEffectSpec::SetPoseFixed { actor, pose } => {
            let _ = reg.register(effect_id, builtin::set_pose_fixed(id(actor), id(pose)));
        }
        BuiltinEffectSpec::SetActorLocation { actor } => {
            let _ = reg.register(effect_id, builtin::set_actor_location(id(actor)));
        }
        BuiltinEffectSpec::SetActorLocationFixed { actor, location } => {
            let _ = reg.register(
                effect_id,
                builtin::set_actor_location_fixed(id(actor), location.as_deref().map(id)),
            );
        }
        BuiltinEffectSpec::AdvanceQuest { quest } => {
            let _ = reg.register(effect_id, builtin::advance_quest(id(quest)));
        }
        BuiltinEffectSpec::AdvanceQuestTo { quest, to_stage } => {
            let _ = reg.register(
                effect_id,
                builtin::advance_quest_to(id(quest), id(to_stage)),
            );
        }
        BuiltinEffectSpec::Travel => {
            let _ = reg.register(effect_id, builtin::travel());
        }
        BuiltinEffectSpec::TravelTo { to } => {
            let _ = reg.register(effect_id, builtin::travel_to(id(to)));
        }
        BuiltinEffectSpec::RestockShop => {
            let _ = reg.register(effect_id, builtin::restock_shop());
        }
        BuiltinEffectSpec::RestockShopFixed { shop } => {
            let _ = reg.register(effect_id, builtin::restock_shop_fixed(id(shop)));
        }
        BuiltinEffectSpec::RollLoot => {
            let _ = reg.register(effect_id, builtin::roll_loot());
        }
        BuiltinEffectSpec::RollLootFixed { table } => {
            let _ = reg.register(effect_id, builtin::roll_loot_fixed(id(table)));
        }
        BuiltinEffectSpec::GrantBundle { grants } => {
            let resolved: Vec<Grant> = grants
                .iter()
                .map(|g| match g {
                    RawGrant::Currency { currency, amount } => Grant::Currency {
                        currency: id(currency),
                        amount: *amount,
                    },
                    RawGrant::Item { item, qty } => Grant::Item {
                        item: id(item),
                        qty: *qty,
                    },
                })
                .collect();
            let _ = reg.register(effect_id, builtin::grant_bundle(resolved));
        }
        BuiltinEffectSpec::AdvanceClock => {
            let _ = reg.register(effect_id, builtin::advance_clock());
        }
        BuiltinEffectSpec::AdvanceClockFixed { minutes } => {
            let _ = reg.register(effect_id, builtin::advance_clock_fixed(*minutes));
        }
    }
}

fn lookup_id(
    interner: &Interner,
    name: &str,
    file: &str,
    step: usize,
    pos: SourcePos,
) -> Result<Id, ToolError> {
    interner.get(name).ok_or_else(|| {
        let mut ds = Diagnostics::new();
        ds.push(Diagnostic::error(
            code::PLAY_RUNTIME_ERROR,
            file,
            pos.line,
            pos.column,
            format!("script.steps[{step}]"),
            format!("unknown identifier `{name}` in playthrough step {step}"),
        ));
        ToolError::Diagnostics(ds)
    })
}

fn resolve_command(
    raw: &RawCommand,
    interner: &Interner,
    file: &str,
    step: usize,
    pos: SourcePos,
) -> Result<EngineCommand, ToolError> {
    let get = |s: &str| lookup_id(interner, s, file, step, pos);
    Ok(match raw {
        RawCommand::Continue => EngineCommand::Continue,
        RawCommand::Choose { index } => EngineCommand::Choose(*index),
        RawCommand::Travel { to } => EngineCommand::Travel { to: get(to)? },
        RawCommand::Buy { shop, item, qty } => EngineCommand::Buy {
            shop: get(shop)?,
            item: get(item)?,
            qty: *qty,
        },
        RawCommand::Sell { shop, item, qty } => EngineCommand::Sell {
            shop: get(shop)?,
            item: get(item)?,
            qty: *qty,
        },
        RawCommand::Transact { shop, lines } => {
            let mut resolved = Vec::with_capacity(lines.len());
            for (kind, item, qty) in lines {
                resolved.push(TradeLine {
                    kind: *kind,
                    item: get(item)?,
                    qty: *qty,
                });
            }
            EngineCommand::Transact {
                shop: get(shop)?,
                lines: resolved,
            }
        }
        RawCommand::Grant { grants } => {
            let mut resolved = Vec::with_capacity(grants.len());
            for g in grants {
                resolved.push(match g {
                    RawGrant::Currency { currency, amount } => Grant::Currency {
                        currency: get(currency)?,
                        amount: *amount,
                    },
                    RawGrant::Item { item, qty } => Grant::Item {
                        item: get(item)?,
                        qty: *qty,
                    },
                });
            }
            EngineCommand::Grant { grants: resolved }
        }
        RawCommand::RollLoot { table } => EngineCommand::RollLoot { table: get(table)? },
        RawCommand::Restock { shop } => EngineCommand::Restock { shop: get(shop)? },
        RawCommand::AdvanceQuest { quest, to_stage } => EngineCommand::AdvanceQuest {
            quest: get(quest)?,
            to_stage: get(to_stage)?,
        },
        RawCommand::SetOutfit { actor, outfit } => EngineCommand::SetOutfit {
            actor: get(actor)?,
            outfit: get(outfit)?,
        },
        RawCommand::SetPose { actor, pose } => EngineCommand::SetPose {
            actor: get(actor)?,
            pose: get(pose)?,
        },
        RawCommand::OpenScreen { screen } => EngineCommand::OpenScreen {
            screen: get(screen)?,
        },
        RawCommand::CloseScreen => EngineCommand::CloseScreen,
        RawCommand::Tick { dt_ms } => EngineCommand::Tick { dt_ms: *dt_ms },
        RawCommand::Save { slot } => EngineCommand::Save { slot: *slot },
        RawCommand::Load { slot } => EngineCommand::Load { slot: *slot },
        RawCommand::Undo => EngineCommand::Undo,
        RawCommand::Redo => EngineCommand::Redo,
        RawCommand::NewGame { seed } => EngineCommand::NewGame { seed: *seed },
    })
}

fn summarize_step(
    index: usize,
    command: String,
    output: &EngineOutput,
    interner: &Interner,
) -> TraceStep {
    let mode = match output.mode {
        Mode::Story => "story".to_string(),
        Mode::Screen(id) => format!("screen:{}", interner.resolve(id).unwrap_or("?")),
        Mode::Minigame(id) => format!("minigame:{}", interner.resolve(id).unwrap_or("?")),
    };
    let (frame_kind, frame_node) = match &output.frame {
        None => ("none".to_string(), None),
        Some(f) => {
            let fk = match f.kind {
                FrameKind::Say => "say",
                FrameKind::Menu => "menu",
                FrameKind::Screen => "screen",
                FrameKind::MinigameRequest => "minigame_request",
                FrameKind::End => "end",
            };
            let fn_name = f.node.and_then(|id| interner.resolve(id)).map(String::from);
            (fk.to_string(), fn_name)
        }
    };
    let events = output
        .events
        .iter()
        .map(|e| event_kind_name(e).to_string())
        .collect();

    TraceStep {
        index,
        command,
        mode,
        frame_kind,
        frame_node,
        events,
        state_hash: output.state_hash,
    }
}

const fn event_kind_name(event: &EngineEvent) -> &'static str {
    match event {
        EngineEvent::HostCommandExecuted { .. } => "HostCommandExecuted",
        EngineEvent::TriggerFired { .. } => "TriggerFired",
        EngineEvent::AchievementUnlocked { .. } => "AchievementUnlocked",
        EngineEvent::AchievementRewardDeferred { .. } => "AchievementRewardDeferred",
        EngineEvent::QuestAdvanced { .. } => "QuestAdvanced",
        EngineEvent::ClueDiscovered { .. } => "ClueDiscovered",
        EngineEvent::TravelArrived(_) => "TravelArrived",
        EngineEvent::TransactionCompleted(_) => "TransactionCompleted",
        EngineEvent::GrantApplied(_) => "GrantApplied",
        EngineEvent::CraftCompleted(_) => "CraftCompleted",
        EngineEvent::LootRolled(_) => "LootRolled",
        EngineEvent::ShopRestocked(_) => "ShopRestocked",
        EngineEvent::CurrencyChanged(_) => "CurrencyChanged",
        EngineEvent::ItemCountChanged(_) => "ItemCountChanged",
        EngineEvent::ActorStatChanged { .. } => "ActorStatChanged",
        EngineEvent::ActorOutfitChanged { .. } => "ActorOutfitChanged",
        EngineEvent::ActorPoseChanged { .. } => "ActorPoseChanged",
        EngineEvent::ActorLocationChanged { .. } => "ActorLocationChanged",
        EngineEvent::ClockAdvanced { .. } => "ClockAdvanced",
        EngineEvent::ScreenOpened { .. } => "ScreenOpened",
        EngineEvent::ScreenClosed { .. } => "ScreenClosed",
        EngineEvent::MinigameStarted { .. } => "MinigameStarted",
        EngineEvent::MinigameFinished { .. } => "MinigameFinished",
        EngineEvent::MinigameAborted { .. } => "MinigameAborted",
        EngineEvent::GameSaved { .. } => "GameSaved",
        EngineEvent::GameLoaded { .. } => "GameLoaded",
        EngineEvent::ProgramPatched { .. } => "ProgramPatched",
        EngineEvent::Undone { .. } => "Undone",
        EngineEvent::Redone { .. } => "Redone",
        EngineEvent::NewGameStarted { .. } => "NewGameStarted",
    }
}

fn verify_expectation(
    file: &str,
    pos: SourcePos,
    actual: &TraceStep,
    expected: &StepExpectation,
    skip_state_hash: bool,
) -> Result<(), ToolError> {
    let fail = |field: &str, exp: String, act: String| -> ToolError {
        let mut ds = Diagnostics::new();
        ds.push(Diagnostic::error(
            code::PLAY_EXPECTATION_MISMATCH,
            file,
            pos.line,
            pos.column,
            format!("script.steps[{}].expect.{field}", actual.index),
            format!(
                "step {} `{field}` mismatch: expected {exp}, actual {act}",
                actual.index
            ),
        ));
        ToolError::Diagnostics(ds)
    };

    if let Some(ref m) = expected.mode {
        if &actual.mode != m {
            return Err(fail("mode", format!("`{m}`"), format!("`{}`", actual.mode)));
        }
    }
    if let Some(ref fk) = expected.frame_kind {
        if &actual.frame_kind != fk {
            return Err(fail(
                "frame_kind",
                format!("`{fk}`"),
                format!("`{}`", actual.frame_kind),
            ));
        }
    }
    if let Some(ref fn_exp) = expected.frame_node {
        if actual.frame_node.as_deref() != Some(fn_exp.as_str()) {
            return Err(fail(
                "frame_node",
                format!("`{fn_exp}`"),
                format!("{:?}", actual.frame_node),
            ));
        }
    }
    if let Some(ref evs) = expected.events {
        for req in evs {
            if !actual.events.iter().any(|e| e == req) {
                return Err(fail(
                    "events",
                    format!("event `{req}` present"),
                    format!("{:?}", actual.events),
                ));
            }
        }
    }
    if !skip_state_hash {
        if let Some(sh) = expected.state_hash {
            if actual.state_hash != sh {
                return Err(fail(
                    "state_hash",
                    format!("0x{sh:016x}"),
                    format!("0x{:016x}", actual.state_hash),
                ));
            }
        }
    }
    Ok(())
}
