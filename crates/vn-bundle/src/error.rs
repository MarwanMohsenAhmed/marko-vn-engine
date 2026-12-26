//! Typed errors for `.vnbundle` and `.vnpak` encoding, decoding, and archive I/O.

use std::fmt;
use std::path::PathBuf;

/// Unified typed error returned by `vn-bundle` operations.
#[derive(Debug)]
pub enum BundleError {
    /// File or buffer header magic did not match the expected format signature.
    InvalidMagic {
        /// Format label (`"vnbundle"` or `"vnpak"`).
        format: &'static str,
        /// Expected 8-byte magic header.
        expected: [u8; 8],
        /// Actual 8-byte header observed.
        found: [u8; 8],
    },
    /// Format version is unsupported (zero or newer than this crate supports).
    UnsupportedVersion {
        /// Format label (`"vnbundle"` or `"vnpak"`).
        format: &'static str,
        /// Version number found in the header.
        found: u32,
        /// Maximum format version supported by this build.
        max_supported: u32,
    },
    /// Input ended before the expected number of bytes was read.
    Truncated {
        /// Short label for the field or section being decoded.
        context: &'static str,
        /// Minimum bytes required.
        expected: usize,
        /// Remaining bytes available.
        actual: usize,
    },
    /// Extra unparsed bytes remained after the end of a valid payload.
    TrailingBytes {
        /// Format label (`"vnbundle"` or `"vnpak"`).
        format: &'static str,
        /// Number of unexpected trailing bytes.
        count: usize,
    },
    /// FNV-1a 64-bit integrity checksum did not match the stored value.
    ChecksumMismatch {
        /// Context where the checksum failed (e.g. `"vnbundle"`, `"vnpak"`, or entry id).
        context: String,
        /// Checksum stored in the header or index.
        expected: u64,
        /// Checksum computed from the observed bytes.
        actual: u64,
    },
    /// Structural, semantic, or limit violation in encoded data.
    InvalidData {
        /// Short label for the field or section being decoded or encoded.
        context: &'static str,
        /// Human-readable description of the violation.
        message: String,
    },
    /// Path rejected by archive relative-path validation (traversal, absolute, drive, NUL).
    InvalidPath {
        /// The rejected path string.
        path: String,
        /// Static explanation of why the path was rejected.
        reason: &'static str,
    },
    /// Duplicate asset or entry identifier inside a `.vnpak` archive.
    DuplicateEntry {
        /// Duplicate entry identifier.
        id: String,
    },
    /// Requested asset identifier was not found in a `.vnpak` archive.
    EntryNotFound {
        /// Missing entry identifier.
        id: String,
    },
    /// Filesystem I/O failure.
    Io {
        /// Optional path involved in the failed I/O operation.
        path: Option<PathBuf>,
        /// Short static label describing the operation.
        operation: &'static str,
        /// Underlying OS I/O error.
        source: std::io::Error,
    },
    /// Underlying `vn-core` error while reconstructing interner or expressions.
    Core(vn_core::Error),
    /// Underlying `vn-story` error while reconstructing a [`vn_story::Program`].
    Story(vn_story::ProgramError),
    /// Underlying `vn-actor` error while reconstructing an [`vn_actor::ActorCatalog`].
    Actor(vn_actor::CatalogError),
    /// Underlying `vn-world` error while reconstructing a [`vn_world::WorldCatalog`].
    World(vn_world::CatalogError),
    /// Underlying `vn-sim` error while reconstructing a [`vn_sim::SimCatalog`].
    Sim(vn_sim::CatalogError),
}

impl fmt::Display for BundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic {
                format,
                expected,
                found,
            } => write!(
                f,
                "invalid {format} magic: expected {expected:?}, found {found:?}"
            ),
            Self::UnsupportedVersion {
                format,
                found,
                max_supported,
            } => write!(
                f,
                "unsupported {format} format version {found} (max supported: {max_supported})"
            ),
            Self::Truncated {
                context,
                expected,
                actual,
            } => write!(
                f,
                "truncated input while reading {context}: expected {expected} byte(s), found {actual}"
            ),
            Self::TrailingBytes { format, count } => {
                write!(f, "{format} has {count} unexpected trailing byte(s)")
            }
            Self::ChecksumMismatch {
                context,
                expected,
                actual,
            } => write!(
                f,
                "checksum mismatch in {context}: expected 0x{expected:016x}, computed 0x{actual:016x}"
            ),
            Self::InvalidData { context, message } => {
                write!(f, "invalid data in {context}: {message}")
            }
            Self::InvalidPath { path, reason } => {
                write!(f, "invalid archive path `{path}`: {reason}")
            }
            Self::DuplicateEntry { id } => write!(f, "duplicate archive entry id `{id}`"),
            Self::EntryNotFound { id } => write!(f, "archive entry not found: `{id}`"),
            Self::Io {
                path: Some(p),
                operation,
                source,
            } => write!(f, "I/O error during {operation} on `{}`: {source}", p.display()),
            Self::Io {
                path: None,
                operation,
                source,
            } => write!(f, "I/O error during {operation}: {source}"),
            Self::Core(e) => write!(f, "core decode error: {e}"),
            Self::Story(e) => write!(f, "story program decode error: {e}"),
            Self::Actor(e) => write!(f, "actor catalog decode error: {e}"),
            Self::World(e) => write!(f, "world catalog decode error: {e}"),
            Self::Sim(e) => write!(f, "sim catalog decode error: {e}"),
        }
    }
}

impl std::error::Error for BundleError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Core(e) => Some(e),
            Self::Story(e) => Some(e),
            Self::Actor(e) => Some(e),
            Self::World(e) => Some(e),
            Self::Sim(e) => Some(e),
            Self::InvalidMagic { .. }
            | Self::UnsupportedVersion { .. }
            | Self::Truncated { .. }
            | Self::TrailingBytes { .. }
            | Self::ChecksumMismatch { .. }
            | Self::InvalidData { .. }
            | Self::InvalidPath { .. }
            | Self::DuplicateEntry { .. }
            | Self::EntryNotFound { .. } => None,
        }
    }
}

impl From<vn_core::Error> for BundleError {
    fn from(err: vn_core::Error) -> Self {
        Self::Core(err)
    }
}

impl From<vn_story::ProgramError> for BundleError {
    fn from(err: vn_story::ProgramError) -> Self {
        Self::Story(err)
    }
}

impl From<vn_actor::CatalogError> for BundleError {
    fn from(err: vn_actor::CatalogError) -> Self {
        Self::Actor(err)
    }
}

impl From<vn_world::CatalogError> for BundleError {
    fn from(err: vn_world::CatalogError) -> Self {
        Self::World(err)
    }
}

impl From<vn_sim::CatalogError> for BundleError {
    fn from(err: vn_sim::CatalogError) -> Self {
        Self::Sim(err)
    }
}
