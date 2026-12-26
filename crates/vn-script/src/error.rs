//! Typed errors returned by `vn-script`.

use std::fmt;

/// Errors produced when compiling or executing a sandboxed Rhai script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptError {
    /// Syntax or AST validation error.
    Compile(String),
    /// Script exceeded the deterministic operation budget.
    OpLimit {
        /// Configured cap.
        limit: u64,
        /// Underlying message.
        message: String,
    },
    /// Script failed at runtime (division by zero, stack overflow, size cap, etc.).
    Runtime(String),
    /// Unsupported return value type from a script node.
    UnsupportedReturnType(String),
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Compile(msg) => write!(f, "script compile error: {msg}"),
            Self::OpLimit { limit, message } => {
                write!(f, "script exceeded op limit ({limit}): {message}")
            }
            Self::Runtime(msg) => write!(f, "script runtime error: {msg}"),
            Self::UnsupportedReturnType(ty) => {
                write!(f, "unsupported script return type: {ty}")
            }
        }
    }
}

impl std::error::Error for ScriptError {}
