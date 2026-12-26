//! Deterministic `std.run_rhai` host handler bridging `vn-script` into `vn-runtime`.
//!
//! Guarantees:
//! - Uses `ctx.state_mut().rng_mut().next_u64()` for seeded deterministic RNG.
//! - Applies buffered [`ScriptMutation`]s only after the script finishes cleanly within
//!   all sandbox limits; any script or sim error returns `Err(RuntimeError)` so
//!   `vn-runtime::Engine` rolls back the step atomically.

use std::collections::BTreeMap;

use vn_core::{Id, Interner, Value};
use vn_runtime::{EngineEvent, HostContext, HostRegistry, RegistryError, RuntimeError};
use vn_script::{eval_script, ScriptMutation, ScriptSnapshot, ScriptValue};
use vn_state::GameState;

/// Canonical host effect name for running a sandboxed Rhai script inside a story node.
pub const STD_RUN_RHAI: &str = "std.run_rhai";

/// Builds a read-only [`ScriptSnapshot`] from a live [`GameState`] and [`Interner`].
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
        day: 0,
        time_slot: 0,
        rng_seed,
    }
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

    let seed = ctx.state_mut().rng_mut().next_u64();
    let snap = build_script_snapshot(ctx.state(), ctx.interner(), seed);
    let output = eval_script(source, &snap).map_err(|e| RuntimeError::InvalidArgument {
        phase,
        effect: Some(effect),
        reason: format!("Rhai script error: {e}"),
    })?;

    for mutation in output.mutations {
        match mutation {
            ScriptMutation::SetVar { name, value } => {
                let var_id =
                    ctx.interner()
                        .get(&name)
                        .ok_or_else(|| RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: format!("Rhai set_var references uninterned variable '{name}'"),
                        })?;
                ctx.state_mut()
                    .set(var_id, script_value_to_vn(value))
                    .map_err(|e| RuntimeError::InvalidArgument {
                        phase,
                        effect: Some(effect),
                        reason: format!("Rhai set_var('{name}') failed: {e}"),
                    })?;
            }
            ScriptMutation::AddVar { name, delta } => {
                let var_id =
                    ctx.interner()
                        .get(&name)
                        .ok_or_else(|| RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: format!("Rhai add_var references uninterned variable '{name}'"),
                        })?;
                let cur = match ctx.state().get(var_id) {
                    Some(Value::Int(i)) => *i,
                    None => 0,
                    Some(other) => {
                        return Err(RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: format!(
                                "Rhai add_var('{name}') expected integer, found {other:?}"
                            ),
                        });
                    }
                };
                let next = cur
                    .checked_add(delta)
                    .ok_or_else(|| RuntimeError::InvalidArgument {
                        phase,
                        effect: Some(effect),
                        reason: format!("Rhai add_var('{name}') overflowed i64"),
                    })?;
                ctx.state_mut().set(var_id, Value::Int(next)).map_err(|e| {
                    RuntimeError::InvalidArgument {
                        phase,
                        effect: Some(effect),
                        reason: format!("Rhai add_var('{name}') failed: {e}"),
                    }
                })?;
            }
            ScriptMutation::AddCurrency { currency, delta } => {
                let cid =
                    ctx.interner()
                        .get(&currency)
                        .ok_or_else(|| RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: format!("Rhai add_currency unknown currency '{currency}'"),
                        })?;
                let (sim, state) = ctx.sim_and_state_mut();
                let res = if delta >= 0 {
                    sim.add_currency(state, cid, delta)
                } else {
                    let abs = delta
                        .checked_abs()
                        .ok_or_else(|| RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: "Rhai add_currency delta overflow".to_string(),
                        })?;
                    sim.remove_currency(state, cid, abs)
                };
                res.map_err(|e| RuntimeError::InvalidArgument {
                    phase,
                    effect: Some(effect),
                    reason: format!("Rhai add_currency('{currency}', {delta}) failed: {e}"),
                })?;
            }
            ScriptMutation::GiveItem { item, count } => {
                let iid =
                    ctx.interner()
                        .get(&item)
                        .ok_or_else(|| RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: format!("Rhai give_item unknown item '{item}'"),
                        })?;
                let (sim, state) = ctx.sim_and_state_mut();
                if count >= 0 {
                    let qty = u32::try_from(count).map_err(|_| RuntimeError::InvalidArgument {
                        phase,
                        effect: Some(effect),
                        reason: format!("Rhai give_item count out of u32 range: {count}"),
                    })?;
                    sim.add_item(state, iid, qty)
                        .map_err(|e| RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: format!("Rhai give_item('{item}', {count}) failed: {e}"),
                        })?;
                } else {
                    let qty = u32::try_from(count.unsigned_abs()).map_err(|_| {
                        RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: format!("Rhai give_item removal out of u32 range: {count}"),
                        }
                    })?;
                    sim.remove_item(state, iid, qty).map_err(|e| {
                        RuntimeError::InvalidArgument {
                            phase,
                            effect: Some(effect),
                            reason: format!("Rhai give_item('{item}', {count}) failed: {e}"),
                        }
                    })?;
                }
            }
        }
    }

    Ok(Vec::new())
}
