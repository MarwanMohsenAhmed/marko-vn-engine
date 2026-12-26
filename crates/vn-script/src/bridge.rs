//! Read-only game snapshot and transactional mutation buffer for Rhai scripts.

use std::collections::BTreeMap;

/// Deterministic value types allowed across the Rhai boundary (integer-only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptValue {
    /// Empty / unit value.
    Null,
    /// Boolean flag.
    Bool(bool),
    /// Exact signed 64-bit integer.
    Int(i64),
    /// UTF-8 string value.
    Str(String),
}

/// Read-only view of game state passed into a sandboxed script invocation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptSnapshot {
    /// Logical game variables keyed by name.
    pub vars: BTreeMap<String, ScriptValue>,
    /// Integer currency balances keyed by currency ID.
    pub currencies: BTreeMap<String, i64>,
    /// Integer inventory item quantities keyed by item ID.
    pub items: BTreeMap<String, i64>,
    /// Logical day counter.
    pub day: i64,
    /// Logical time slot index.
    pub time_slot: i64,
    /// Deterministic RNG seed for this script call (derived from `vn_core::Rng`).
    pub rng_seed: u64,
}

/// Single deterministic state mutation queued by a script.
///
/// Mutations are buffered inside the sandbox and returned ONLY when the script
/// completes cleanly within all limits, keeping rollback and failure atomic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptMutation {
    /// Assign a variable to `value`.
    SetVar {
        /// Variable name.
        name: String,
        /// New value.
        value: ScriptValue,
    },
    /// Increment an integer variable by `delta`.
    AddVar {
        /// Variable name.
        name: String,
        /// Signed integer delta.
        delta: i64,
    },
    /// Adjust a currency balance by `delta`.
    AddCurrency {
        /// Currency ID.
        currency: String,
        /// Signed integer delta.
        delta: i64,
    },
    /// Grant `count` units of an inventory item.
    GiveItem {
        /// Item ID.
        item: String,
        /// Item quantity delta.
        count: i64,
    },
}

/// Successful transactional output of a single sandboxed script execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptOutput {
    /// Return value of the script expression.
    pub value: ScriptValue,
    /// Ordered deterministic mutations to commit atomically in `vn-runtime`.
    pub mutations: Vec<ScriptMutation>,
    /// Updated RNG seed state after any `rng_range` calls inside the script.
    pub next_rng_seed: u64,
}
