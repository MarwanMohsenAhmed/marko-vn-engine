//! Deterministic `std.run_rhai` host handler bridging `vn-script` into `vn-runtime`.
//!
//! Guarantees:
//! - Uses a trial clone of `GameState` (including its seeded deterministic RNG) so any
//!   compile, sandbox-limit, runtime, or mutation error leaves `GameState` 100% untouched.
//! - Populates `vars`, `currencies`, `items`, `day`, and `time_slot` consistently from
//!   `GameState`, `SimCatalog`, and `Clock` for both story-node execution and editor REPL.
//! - Loads project `scripts/*.rhai` files through `vn_tools::resolve_safe_relative_path`
//!   so symlinks or traversal outside the project root are rejected.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use vn_core::{Id, Interner, Value};
use vn_runtime::{EngineEvent, HostContext, HostRegistry, RegistryError, RuntimeError};
use vn_script::{eval_script, ScriptMutation, ScriptSnapshot, ScriptValue};
use vn_sim::SimCatalog;
use vn_state::GameState;
use vn_tools::resolve_safe_relative_path;

/// Canonical host effect name for running a sandboxed Rhai script inside a story node.
pub const STD_RUN_RHAI: &str = "std.run_rhai";

/// Filesystem or path-jail error produced while loading `scripts/*.rhai` files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptLoadError {
    /// Affected filesystem path.
    pub path: PathBuf,
    /// Human-readable error message.
    pub message: String,
}

impl fmt::Display for ScriptLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

impl std::error::Error for ScriptLoadError {}

/// Builds a read-only [`ScriptSnapshot`] from a live [`GameState`] and [`Interner`].
///
/// Populates `vars`, `day`, and `time_slot` from `state.clock()`. For snapshots that
/// also include `currencies` and `items` from [`SimCatalog`], use
/// [`build_script_snapshot_with_sim`].
#[must_use]
pub fn build_script_snapshot(
    state: &GameState,
    interner: &Interner,
    rng_seed: u64,
) -> ScriptSnapshot {
    let mut vars = BTreeMap::new();
    for (id, val) in state.iter() {
        let Some(name) = interner.resolve(id) else {
            continue;
        };
        let sv = match val {
            Value::Null => ScriptValue::Null,
            Value::Bool(b) => ScriptValue::Bool(*b),
            Value::Int(i) => ScriptValue::Int(*i),
            Value::Str(s) => ScriptValue::Str(s.clone()),
            Value::Id(ref_id) => interner
                .resolve(*ref_id)
                .map(|s| ScriptValue::Str(s.to_string()))
                .unwrap_or_else(|| ScriptValue::Int(i64::from(ref_id.raw()))),
            // Floats are intentionally excluded from integer-only Rhai snapshots.
            Value::Float(_) => continue,
        };
        vars.insert(name.to_string(), sv);
    }
    ScriptSnapshot {
        vars,
        currencies: BTreeMap::new(),
        items: BTreeMap::new(),
        day: i64::try_from(state.clock().day()).unwrap_or(i64::MAX),
        time_slot: i64::from(state.clock().minute_of_day()),
        rng_seed,
    }
}

/// Builds a full read-only [`ScriptSnapshot`] including `currencies` and `items` from `sim`.
#[must_use]
pub fn build_script_snapshot_with_sim(
    state: &GameState,
    sim: &SimCatalog,
    interner: &Interner,
    rng_seed: u64,
) -> ScriptSnapshot {
    let mut snap = build_script_snapshot(state, interner, rng_seed);
    for cdef in sim.currencies() {
        if let Some(name) = interner.resolve(cdef.id) {
            if let Ok(bal) = sim.balance(state, cdef.id) {
                snap.currencies.insert(name.to_string(), bal);
            }
        }
    }
    for idef in sim.items() {
        if let Some(name) = interner.resolve(idef.id) {
            if let Ok(cnt) = sim.count(state, idef.id) {
                snap.items.insert(name.to_string(), i64::from(cnt));
            }
        }
    }
    snap
}

/// Converts a [`ScriptValue`] back into a [`vn_core::Value`].
#[must_use]
pub fn script_value_to_vn(v: ScriptValue) -> Value {
    match v {
        ScriptValue::Null => Value::Null,
        ScriptValue::Bool(b) => Value::Bool(b),
        ScriptValue::Int(i) => Value::Int(i),
        ScriptValue::Str(s) => Value::Str(s),
    }
}

/// Applies `mutations` sequentially to a trial clone of `state` using `sim` and `interner`.
///
/// Returns the updated [`GameState`] only if every mutation succeeds; on any error,
/// the caller's `state` is never mutated (zero partial mutation).
pub fn apply_script_mutations_transactional(
    state: &GameState,
    sim: &SimCatalog,
    interner: &Interner,
    mutations: &[ScriptMutation],
) -> Result<GameState, String> {
    let mut trial = state.clone();
    for mutation in mutations {
        match mutation {
            ScriptMutation::SetVar { name, value } => {
                let var_id = interner.get(name).ok_or_else(|| {
                    format!("Rhai set_var references uninterned variable '{name}'")
                })?;
                trial
                    .set(var_id, script_value_to_vn(value.clone()))
                    .map_err(|e| format!("Rhai set_var('{name}') failed: {e}"))?;
            }
            ScriptMutation::AddVar { name, delta } => {
                let var_id = interner.get(name).ok_or_else(|| {
                    format!("Rhai add_var references uninterned variable '{name}'")
                })?;
                let cur = match trial.get(var_id) {
                    Some(Value::Int(i)) => *i,
                    None => 0,
                    Some(other) => {
                        return Err(format!(
                            "Rhai add_var('{name}') expected integer, found {other:?}"
                        ));
                    }
                };
                let next = cur
                    .checked_add(*delta)
                    .ok_or_else(|| format!("Rhai add_var('{name}') overflowed i64"))?;
                trial
                    .set(var_id, Value::Int(next))
                    .map_err(|e| format!("Rhai add_var('{name}') failed: {e}"))?;
            }
            ScriptMutation::AddCurrency { currency, delta } => {
                let cid = interner
                    .get(currency)
                    .ok_or_else(|| format!("Rhai add_currency unknown currency '{currency}'"))?;
                let res = if *delta >= 0 {
                    sim.add_currency(&mut trial, cid, *delta)
                } else {
                    let abs = delta
                        .checked_abs()
                        .ok_or_else(|| "Rhai add_currency delta overflow".to_string())?;
                    sim.remove_currency(&mut trial, cid, abs)
                };
                res.map_err(|e| format!("Rhai add_currency('{currency}', {delta}) failed: {e}"))?;
            }
            ScriptMutation::GiveItem { item, count } => {
                let iid = interner
                    .get(item)
                    .ok_or_else(|| format!("Rhai give_item unknown item '{item}'"))?;
                if *count >= 0 {
                    let qty = u32::try_from(*count)
                        .map_err(|_| format!("Rhai give_item count out of u32 range: {count}"))?;
                    sim.add_item(&mut trial, iid, qty)
                        .map_err(|e| format!("Rhai give_item('{item}', {count}) failed: {e}"))?;
                } else {
                    let qty = u32::try_from(count.unsigned_abs())
                        .map_err(|_| format!("Rhai give_item removal out of u32 range: {count}"))?;
                    sim.remove_item(&mut trial, iid, qty)
                        .map_err(|e| format!("Rhai give_item('{item}', {count}) failed: {e}"))?;
                }
            }
        }
    }
    Ok(trial)
}

/// Safely loads all `scripts/*.rhai` files from `project_root` into a deterministic map
/// keyed by file stem (e.g. `scripts/bonus.rhai` -> `"bonus"`).
///
/// Missing `scripts/` directory returns an empty map; symlink or path traversal escapes
/// outside `project_root` return [`ScriptLoadError`].
pub fn load_project_rhai_scripts(
    project_root: &Path,
) -> Result<BTreeMap<String, String>, ScriptLoadError> {
    let mut scripts = BTreeMap::new();
    let scripts_rel = "scripts";
    let scripts_dir =
        resolve_safe_relative_path(project_root, scripts_rel).map_err(|e| ScriptLoadError {
            path: project_root.join(scripts_rel),
            message: format!("unsafe scripts directory '{scripts_rel}': {e}"),
        })?;
    let entries = match fs::read_dir(&scripts_dir) {
        Ok(rd) => rd,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(scripts),
        Err(err) => {
            return Err(ScriptLoadError {
                path: scripts_dir,
                message: err.to_string(),
            });
        }
    };

    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| ScriptLoadError {
            path: scripts_dir.clone(),
            message: e.to_string(),
        })?;
        let file_name = entry.file_name();
        let Some(name_str) = file_name.to_str() else {
            continue;
        };
        if name_str.ends_with(".rhai") {
            names.push(name_str.to_string());
        }
    }
    names.sort();

    for name in names {
        let rel = format!("scripts/{name}");
        let safe_path =
            resolve_safe_relative_path(project_root, &rel).map_err(|e| ScriptLoadError {
                path: project_root.join(&rel),
                message: format!("unsafe script path '{rel}': {e}"),
            })?;
        let text = fs::read_to_string(&safe_path).map_err(|e| ScriptLoadError {
            path: safe_path,
            message: e.to_string(),
        })?;
        let stem = name.trim_end_matches(".rhai").to_string();
        scripts.insert(stem, text);
    }

    Ok(scripts)
}

/// Registers the deterministic [`STD_RUN_RHAI`] handler on `hosts`.
///
/// Story nodes invoke it with either:
/// - `args: { "script": "<name>" }` referencing an entry in `scripts`, or
/// - `args: { "code": "<inline rhai>" }` for inline scripts.
pub fn register_rhai_host(
    hosts: &mut HostRegistry,
    interner: &mut Interner,
    scripts: BTreeMap<String, String>,
) -> Result<(), RegistryError> {
    let effect_id = interner.intern(STD_RUN_RHAI);
    let script_key = interner.intern("script");
    let code_key = interner.intern("code");

    hosts.register_named_fn(effect_id, move |ctx, effect, args| {
        execute_rhai_effect(ctx, effect, args, script_key, code_key, &scripts)
    })?;
    Ok(())
}

fn execute_rhai_effect(
    ctx: &mut HostContext<'_>,
    effect: Id,
    args: &BTreeMap<Id, Value>,
    script_key: Id,
    code_key: Id,
    scripts: &BTreeMap<String, String>,
) -> Result<Vec<EngineEvent>, RuntimeError> {
    let phase = ctx.phase();
    let source = if let Some(Value::Str(inline)) = args.get(&code_key) {
        inline.as_str()
    } else if let Some(Value::Str(name)) = args.get(&script_key) {
        scripts
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason: format!("unknown Rhai script '{name}'"),
            })?
    } else {
        return Err(RuntimeError::InvalidArgument {
            phase,
            effect: Some(effect),
            reason: "std.run_rhai requires string arg 'code' or 'script'".to_string(),
        });
    };

    // Clone state before advancing RNG or applying mutations so any failure leaves
    // GameState (including RNG) 100% untouched.
    let mut trial = ctx.state().clone();
    let seed = trial.rng_mut().next_u64();
    let snap = build_script_snapshot_with_sim(&trial, ctx.sim(), ctx.interner(), seed);
    let output = eval_script(source, &snap).map_err(|e| RuntimeError::InvalidArgument {
        phase,
        effect: Some(effect),
        reason: format!("Rhai script error: {e}"),
    })?;

    let committed =
        apply_script_mutations_transactional(&trial, ctx.sim(), ctx.interner(), &output.mutations)
            .map_err(|reason| RuntimeError::InvalidArgument {
                phase,
                effect: Some(effect),
                reason,
            })?;

    *ctx.state_mut() = committed;
    Ok(Vec::new())
}
