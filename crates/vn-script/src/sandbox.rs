//! Hard-capped deterministic Rhai sandbox (`Engine::new_raw()` + safe packages only).

use std::sync::{Arc, Mutex};

use rhai::packages::{
    BasicArrayPackage, BasicMathPackage, BasicStringPackage, CorePackage, LogicPackage, Package,
};
use rhai::{Dynamic, Engine, EvalAltResult, ImmutableString, AST};
use vn_core::Rng;

use crate::bridge::{ScriptMutation, ScriptOutput, ScriptSnapshot, ScriptValue};
use crate::error::ScriptError;

/// Default maximum script operations per execution.
pub const DEFAULT_MAX_OPERATIONS: u64 = 10_000;
/// Default maximum nested function call levels.
pub const DEFAULT_MAX_CALL_LEVELS: usize = 16;
/// Default maximum string length in bytes.
pub const DEFAULT_MAX_STRING_SIZE: usize = 4_096;
/// Default maximum array length.
pub const DEFAULT_MAX_ARRAY_SIZE: usize = 256;
/// Default maximum map entry count.
pub const DEFAULT_MAX_MAP_SIZE: usize = 128;

/// Configurable resource limits for a [`ScriptSandbox`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SandboxLimits {
    /// Maximum VM operations allowed per run.
    pub max_operations: u64,
    /// Maximum call-stack depth.
    pub max_call_levels: usize,
    /// Maximum string size in bytes.
    pub max_string_size: usize,
    /// Maximum array length.
    pub max_array_size: usize,
    /// Maximum map entry count.
    pub max_map_size: usize,
}

impl Default for SandboxLimits {
    fn default() -> Self {
        Self {
            max_operations: DEFAULT_MAX_OPERATIONS,
            max_call_levels: DEFAULT_MAX_CALL_LEVELS,
            max_string_size: DEFAULT_MAX_STRING_SIZE,
            max_array_size: DEFAULT_MAX_ARRAY_SIZE,
            max_map_size: DEFAULT_MAX_MAP_SIZE,
        }
    }
}

/// Reusable deterministic Rhai sandbox builder.
#[derive(Debug, Clone, Default)]
pub struct ScriptSandbox {
    limits: SandboxLimits,
}

impl ScriptSandbox {
    /// Creates a sandbox with explicit [`SandboxLimits`].
    #[must_use]
    pub const fn with_limits(limits: SandboxLimits) -> Self {
        Self { limits }
    }

    /// Compiles `source` strictly without executing it (for live editor validation).
    pub fn compile(&self, source: &str) -> Result<AST, ScriptError> {
        let engine = self.build_base_engine();
        engine
            .compile(source)
            .map_err(|e| ScriptError::Compile(e.to_string()))
    }

    /// Evaluates `source` against a read-only `snapshot`, returning buffered mutations
    /// only if execution succeeds cleanly within all sandbox caps.
    pub fn eval(
        &self,
        source: &str,
        snapshot: &ScriptSnapshot,
    ) -> Result<ScriptOutput, ScriptError> {
        let ast = self.compile(source)?;
        self.eval_ast(&ast, snapshot)
    }

    /// Evaluates a pre-compiled [`AST`] against `snapshot` transactionally.
    pub fn eval_ast(
        &self,
        ast: &AST,
        snapshot: &ScriptSnapshot,
    ) -> Result<ScriptOutput, ScriptError> {
        let mut engine = self.build_base_engine();

        let snap = Arc::new(snapshot.clone());
        let mutations: Arc<Mutex<Vec<ScriptMutation>>> = Arc::new(Mutex::new(Vec::new()));
        let rng: Arc<Mutex<Rng>> = Arc::new(Mutex::new(Rng::from_seed(snapshot.rng_seed)));

        // Read-only state queries.
        {
            let s = Arc::clone(&snap);
            engine.register_fn("get_var", move |name: ImmutableString| -> Dynamic {
                match s.vars.get(name.as_str()) {
                    Some(ScriptValue::Null) | None => Dynamic::UNIT,
                    Some(ScriptValue::Bool(b)) => Dynamic::from(*b),
                    Some(ScriptValue::Int(i)) => Dynamic::from(*i),
                    Some(ScriptValue::Str(st)) => Dynamic::from(st.clone()),
                }
            });
        }
        {
            let s = Arc::clone(&snap);
            engine.register_fn("currency", move |id: ImmutableString| -> i64 {
                s.currencies.get(id.as_str()).copied().unwrap_or(0)
            });
        }
        {
            let s = Arc::clone(&snap);
            engine.register_fn("item_count", move |id: ImmutableString| -> i64 {
                s.items.get(id.as_str()).copied().unwrap_or(0)
            });
        }
        {
            let s = Arc::clone(&snap);
            engine.register_fn("has_item", move |id: ImmutableString| -> bool {
                s.items.get(id.as_str()).copied().unwrap_or(0) > 0
            });
        }
        {
            let s = Arc::clone(&snap);
            engine.register_fn("day", move || -> i64 { s.day });
        }
        {
            let s = Arc::clone(&snap);
            engine.register_fn("time_slot", move || -> i64 { s.time_slot });
        }

        // Deterministic seeded RNG only (never wall-clock or OS entropy).
        // Delegates to `vn_core::Rng::next_range_inclusive` so full `[i64::MIN, i64::MAX]`
        // and spans exceeding `i64::MAX` never divide by zero, overflow, or suffer modulo bias.
        {
            let r = Arc::clone(&rng);
            engine.register_fn("rng_range", move |min: i64, max: i64| -> i64 {
                if max <= min {
                    return min;
                }
                if let Ok(mut guard) = r.lock() {
                    return guard.next_range_inclusive(min, max).unwrap_or(min);
                }
                min
            });
        }

        // Transactional mutation queue (never mutates Engine state directly!).
        {
            let m = Arc::clone(&mutations);
            engine.register_fn("set_var", move |name: ImmutableString, val: Dynamic| {
                if let Some(sv) = dynamic_to_value(&val) {
                    if let Ok(mut guard) = m.lock() {
                        guard.push(ScriptMutation::SetVar {
                            name: name.to_string(),
                            value: sv,
                        });
                    }
                }
            });
        }
        {
            let m = Arc::clone(&mutations);
            engine.register_fn("add_var", move |name: ImmutableString, delta: i64| {
                if let Ok(mut guard) = m.lock() {
                    guard.push(ScriptMutation::AddVar {
                        name: name.to_string(),
                        delta,
                    });
                }
            });
        }
        {
            let m = Arc::clone(&mutations);
            engine.register_fn(
                "add_currency",
                move |currency: ImmutableString, delta: i64| {
                    if let Ok(mut guard) = m.lock() {
                        guard.push(ScriptMutation::AddCurrency {
                            currency: currency.to_string(),
                            delta,
                        });
                    }
                },
            );
        }
        {
            let m = Arc::clone(&mutations);
            engine.register_fn("give_item", move |item: ImmutableString, count: i64| {
                if let Ok(mut guard) = m.lock() {
                    guard.push(ScriptMutation::GiveItem {
                        item: item.to_string(),
                        count,
                    });
                }
            });
        }

        let result: Dynamic = engine.eval_ast(ast).map_err(|err| match *err {
            EvalAltResult::ErrorTooManyOperations(_) => ScriptError::OpLimit {
                limit: self.limits.max_operations,
                message: err.to_string(),
            },
            other => ScriptError::Runtime(other.to_string()),
        })?;

        let value = dynamic_to_value(&result)
            .ok_or_else(|| ScriptError::UnsupportedReturnType(result.type_name().to_string()))?;
        let buffered = mutations.lock().map(|g| g.clone()).unwrap_or_default();
        let next_rng_seed = rng
            .lock()
            .map(|mut g| g.next_u64())
            .unwrap_or(snapshot.rng_seed);

        Ok(ScriptOutput {
            value,
            mutations: buffered,
            next_rng_seed,
        })
    }

    fn build_base_engine(&self) -> Engine {
        let mut engine = Engine::new_raw();
        engine.register_global_module(CorePackage::new().as_shared_module());
        engine.register_global_module(BasicMathPackage::new().as_shared_module());
        engine.register_global_module(LogicPackage::new().as_shared_module());
        engine.register_global_module(BasicArrayPackage::new().as_shared_module());
        engine.register_global_module(BasicStringPackage::new().as_shared_module());

        engine.on_print(|_| {});
        engine.on_debug(|_, _, _| {});
        engine.disable_symbol("eval");

        engine.set_max_operations(self.limits.max_operations);
        engine.set_max_call_levels(self.limits.max_call_levels);
        engine.set_max_expr_depths(32, 16);
        engine.set_max_string_size(self.limits.max_string_size);
        engine.set_max_array_size(self.limits.max_array_size);
        engine
    }
}

/// Convenience helper compiling `source` with default [`SandboxLimits`].
pub fn compile_script(source: &str) -> Result<AST, ScriptError> {
    ScriptSandbox::default().compile(source)
}

/// Convenience helper evaluating `source` with default [`SandboxLimits`].
pub fn eval_script(source: &str, snapshot: &ScriptSnapshot) -> Result<ScriptOutput, ScriptError> {
    ScriptSandbox::default().eval(source, snapshot)
}

fn dynamic_to_value(val: &Dynamic) -> Option<ScriptValue> {
    if val.is_unit() {
        Some(ScriptValue::Null)
    } else if let Some(b) = val.clone().try_cast::<bool>() {
        Some(ScriptValue::Bool(b))
    } else if let Some(i) = val.clone().try_cast::<i64>() {
        Some(ScriptValue::Int(i))
    } else {
        val.clone().try_cast::<String>().map(ScriptValue::Str)
    }
}
