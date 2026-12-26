//! Typed top-level errors for `vn-tools` with `std::error::Error::source()` chaining.

use std::fmt;
use std::path::PathBuf;

use crate::diagnostic::Diagnostics;

/// Unified typed error returned by `vn-tools` operations.
#[derive(Debug)]
pub enum ToolError {
    /// Filesystem I/O failure with path and operation context.
    Io {
        /// Path involved in the failed I/O operation.
        path: PathBuf,
        /// Short static label describing the operation (e.g. `"read_file"`, `"atomic_write"`).
        operation: &'static str,
        /// Underlying OS I/O error.
        source: std::io::Error,
    },
    /// One or more validation, schema, compilation, or playthrough diagnostics failed the operation.
    Diagnostics(Diagnostics),
    /// Invalid CLI usage or argument parsing failure.
    Usage {
        /// Human-readable usage error description.
        message: String,
    },
    /// Underlying `vn-runtime` failure during playthrough execution.
    Runtime {
        /// Playthrough step index where the failure occurred (if applicable).
        step: Option<usize>,
        /// Underlying runtime error.
        source: Box<vn_runtime::RuntimeError>,
    },
    /// Underlying `vn-save` failure while managing an isolated playthrough save store.
    Save {
        /// Underlying save store error.
        source: vn_save::SaveError,
    },
    /// Underlying `vn-bundle` failure while writing `.vnbundle` or `.vnpak` outputs.
    Bundle {
        /// Underlying bundle/archive error.
        source: vn_bundle::BundleError,
    },
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io {
                path,
                operation,
                source,
            } => write!(
                f,
                "I/O error during {operation} on `{}`: {source}",
                path.display()
            ),
            Self::Diagnostics(diags) => write!(
                f,
                "operation failed with {} error(s) and {} warning(s)",
                diags.error_count(),
                diags.warning_count()
            ),
            Self::Usage { message } => write!(f, "usage error: {message}"),
            Self::Runtime {
                step: Some(step),
                source,
            } => write!(f, "runtime error at playthrough step {step}: {source}"),
            Self::Runtime { step: None, source } => write!(f, "runtime error: {source}"),
            Self::Save { source } => write!(f, "save store error: {source}"),
            Self::Bundle { source } => write!(f, "bundle error: {source}"),
        }
    }
}

impl std::error::Error for ToolError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Runtime { source, .. } => Some(source.as_ref()),
            Self::Save { source } => Some(source),
            Self::Bundle { source } => Some(source),
            Self::Diagnostics(_) | Self::Usage { .. } => None,
        }
    }
}

impl From<Diagnostics> for ToolError {
    fn from(diags: Diagnostics) -> Self {
        Self::Diagnostics(diags)
    }
}

impl From<vn_bundle::BundleError> for ToolError {
    fn from(source: vn_bundle::BundleError) -> Self {
        Self::Bundle { source }
    }
}
