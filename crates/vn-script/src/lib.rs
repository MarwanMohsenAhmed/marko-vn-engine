//! `vn-script` — Sandboxed, deterministic, integer-only Rhai script nodes.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - `no_float` + `only_i64` (no cross-CPU float drift affecting `state_hash`)
//! - Hard caps on operations, call depth, expression depth, strings, arrays, and maps
//! - Zero ambient authority (no FS, clock, env, network, or unseeded RNG)
//! - Transactional [`ScriptMutation`] buffer — zero partial state leaks on error

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod bridge;
pub mod error;
pub mod sandbox;

pub use crate::bridge::{ScriptMutation, ScriptOutput, ScriptSnapshot, ScriptValue};
pub use crate::error::ScriptError;
pub use crate::sandbox::{
    compile_script, eval_script, SandboxLimits, ScriptSandbox, DEFAULT_MAX_ARRAY_SIZE,
    DEFAULT_MAX_CALL_LEVELS, DEFAULT_MAX_MAP_SIZE, DEFAULT_MAX_OPERATIONS, DEFAULT_MAX_STRING_SIZE,
};
