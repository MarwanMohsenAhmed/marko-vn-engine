//! Strongly typed error definitions for `vn-save`.

use std::fmt;
use std::path::PathBuf;

use vn_core::Id;

/// Identifies a logical save target within a [`crate::SaveStore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotTarget {
    /// A numbered run save slot (`slot-<n>.sav`).
    Run(u32),
    /// The persistent player profile (`profile.sav`).
    Profile,
}

impl fmt::Display for SlotTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Run(slot) => write!(f, "run slot {slot}"),
            Self::Profile => f.write_str("profile"),
        }
    }
}

/// Specific syntax or lexical violation reported by the strict JSON parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseErrorKind {
    /// Input ended before a complete JSON value was parsed.
    UnexpectedEof,
    /// Encountered an unexpected byte or token.
    UnexpectedByte(u8),
    /// Encountered non-whitespace bytes after the root JSON value.
    TrailingData,
    /// An object contained the same key more than once.
    DuplicateKey(String),
    /// A JSON string contained an unescaped ASCII control character (`0x00..=0x1F`).
    UnescapedControlChar(u8),
    /// A JSON string contained an invalid escape sequence.
    InvalidEscape,
    /// A `\uXXXX` escape sequence contained invalid hex digits.
    InvalidHexEscape,
    /// A `\uXXXX` escape sequence contained an unpaired UTF-16 surrogate.
    LoneSurrogate(u16),
    /// A JSON number had a fractional part or exponent (only integers are permitted).
    NonIntegerNumber,
    /// A JSON number had a forbidden leading zero (e.g., `01` or `-01`).
    LeadingZero,
    /// A JSON integer overflowed `i64`.
    IntegerOverflow,
    /// JSON nesting depth exceeded [`crate::MAX_JSON_DEPTH`].
    NestingLimitExceeded {
        /// Maximum permitted nesting depth.
        limit: usize,
    },
}

impl fmt::Display for ParseErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => f.write_str("unexpected end of JSON input"),
            Self::UnexpectedByte(b) => write!(f, "unexpected byte 0x{b:02x}"),
            Self::TrailingData => f.write_str("trailing data after JSON value"),
            Self::DuplicateKey(key) => write!(f, "duplicate JSON object key {key:?}"),
            Self::UnescapedControlChar(b) => {
                write!(f, "unescaped control character 0x{b:02x} in string")
            }
            Self::InvalidEscape => f.write_str("invalid string escape sequence"),
            Self::InvalidHexEscape => f.write_str("invalid \\uXXXX hex escape"),
            Self::LoneSurrogate(code) => write!(f, "unpaired UTF-16 surrogate 0x{code:04X}"),
            Self::NonIntegerNumber => {
                f.write_str("non-integer JSON number is not permitted by schema")
            }
            Self::LeadingZero => f.write_str("leading zero in JSON number"),
            Self::IntegerOverflow => f.write_str("JSON integer overflow"),
            Self::NestingLimitExceeded { limit } => {
                write!(f, "JSON nesting depth exceeded limit of {limit}")
            }
        }
    }
}

/// Specific schema validation failure on a parsed save payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaErrorKind {
    /// A required field was missing from a JSON object.
    MissingField {
        /// Name of the missing field.
        field: &'static str,
    },
    /// An unrecognized field was present in a JSON object.
    UnknownField {
        /// Name of the unexpected field.
        field: String,
    },
    /// A field had a different JSON type than required.
    WrongType {
        /// Field or path description.
        field: &'static str,
        /// Expected JSON type name.
        expected: &'static str,
        /// Actual JSON type name.
        found: &'static str,
    },
    /// A decimal string or integer field could not be parsed or overflowed its target type.
    IntegerOverflow {
        /// Field or path description.
        field: &'static str,
    },
    /// A field value violated a domain constraint.
    InvalidValue {
        /// Field or path description.
        field: &'static str,
        /// Static description of the violated constraint.
        reason: &'static str,
    },
    /// An ID field contained `0` ([`Id::INVALID`]).
    InvalidZeroId {
        /// Field where ID `0` appeared.
        field: &'static str,
    },
    /// A `names` table index was out of bounds for the payload's `names` array.
    InvalidNameIndex {
        /// Field where the out-of-bounds index appeared.
        field: &'static str,
        /// The offending index value.
        index: u32,
        /// Length of the `names` table.
        table_len: usize,
    },
    /// The `names` table contained a duplicate raw ID (v1 format).
    DuplicateNameId {
        /// The duplicated raw ID.
        raw_id: u32,
    },
    /// The `names` table contained a duplicate name.
    DuplicateName {
        /// The duplicated name.
        name: String,
    },
    /// A variable list (`vars` or `call_stack.locals`) contained a duplicate key index or raw ID.
    DuplicateVarId {
        /// The duplicated index or raw ID.
        raw_id: u32,
    },
    /// A variable in `vars` referenced a raw ID absent from `names` (v1 format).
    MissingNameForVar {
        /// The unmapped raw ID.
        raw_id: u32,
    },
    /// A float bit pattern decoded to `NaN` or `±infinity`.
    NonFiniteFloatBits {
        /// The offending IEEE 754 bit pattern.
        bits: u64,
    },
    /// The `rng` algorithm tag is not supported.
    UnknownRngAlgorithm {
        /// The unrecognized RNG algorithm tag.
        algorithm: String,
    },
    /// The payload version did not match the envelope header version.
    VersionMismatch {
        /// Version declared in the envelope header.
        header: u32,
        /// Version declared inside the JSON payload.
        payload: u32,
    },
    /// The payload kind did not match the envelope header kind.
    KindMismatch {
        /// Kind declared in the envelope header.
        header: &'static str,
        /// Kind declared inside the JSON payload.
        payload: String,
    },
    /// The payload generation did not match the envelope header generation.
    GenerationMismatch {
        /// Generation declared in the envelope header.
        header: u64,
        /// Generation declared inside the JSON payload.
        payload: u64,
    },
}

impl fmt::Display for SchemaErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingField { field } => write!(f, "missing required field {field:?}"),
            Self::UnknownField { field } => write!(f, "unknown field {field:?}"),
            Self::WrongType {
                field,
                expected,
                found,
            } => write!(f, "field {field:?}: expected {expected}, found {found}"),
            Self::IntegerOverflow { field } => write!(f, "integer overflow in field {field:?}"),
            Self::InvalidValue { field, reason } => {
                write!(f, "invalid value for field {field:?}: {reason}")
            }
            Self::InvalidZeroId { field } => {
                write!(f, "field {field:?} contains invalid ID 0")
            }
            Self::InvalidNameIndex {
                field,
                index,
                table_len,
            } => write!(
                f,
                "field {field:?} references out-of-bounds names index {index} (table len {table_len})"
            ),
            Self::DuplicateNameId { raw_id } => {
                write!(f, "duplicate raw ID {raw_id} in names table")
            }
            Self::DuplicateName { name } => {
                write!(f, "duplicate name {name:?} in names table")
            }
            Self::DuplicateVarId { raw_id } => {
                write!(f, "duplicate variable key {raw_id} in variable list")
            }
            Self::MissingNameForVar { raw_id } => {
                write!(f, "variable raw ID {raw_id} is missing from names table")
            }
            Self::NonFiniteFloatBits { bits } => {
                write!(f, "non-finite float bit pattern 0x{bits:016x}")
            }
            Self::UnknownRngAlgorithm { algorithm } => {
                write!(f, "unknown RNG algorithm tag {algorithm:?}")
            }
            Self::VersionMismatch { header, payload } => write!(
                f,
                "header version {header} does not match payload version {payload}"
            ),
            Self::KindMismatch { header, payload } => write!(
                f,
                "header kind {header:?} does not match payload kind {payload:?}"
            ),
            Self::GenerationMismatch { header, payload } => write!(
                f,
                "header generation {header} does not match payload generation {payload}"
            ),
        }
    }
}

/// Unified, strongly typed error for all `vn-save` operations.
#[derive(Debug)]
pub enum SaveError {
    /// Filesystem I/O failure with the associated path and operation.
    Io {
        /// Path involved in the failed I/O operation.
        path: PathBuf,
        /// Static description of the operation (e.g., `"read"`, `"write"`, `"rename"`).
        operation: &'static str,
        /// Underlying `std::io::Error`.
        source: std::io::Error,
    },
    /// Input exceeded the maximum permitted save size ([`crate::MAX_SAVE_BYTES`]).
    InputTooLarge {
        /// Actual size in bytes.
        size: usize,
        /// Maximum permitted size in bytes.
        limit: usize,
    },
    /// Save file bytes were not valid UTF-8.
    InvalidUtf8 {
        /// Underlying UTF-8 decoding error.
        source: std::str::Utf8Error,
    },
    /// Envelope header line was malformed or missing the magic prefix.
    InvalidHeader {
        /// Static description of the header problem.
        reason: &'static str,
    },
    /// Envelope declared an unsupported format version (future version or no migration path).
    UnsupportedVersion {
        /// Version found in the save file.
        version: u32,
        /// Current supported format version.
        current: u32,
    },
    /// Envelope declared an unexpected or unrecognized save kind.
    UnsupportedKind {
        /// Kind string found in the envelope.
        found: String,
    },
    /// Expected a different save kind (e.g., loading a profile file as a run save).
    UnexpectedKind {
        /// Expected kind (`"run"` or `"profile"`).
        expected: &'static str,
        /// Actual kind found in the envelope.
        found: &'static str,
    },
    /// FNV-1a 64-bit payload checksum did not match the envelope header.
    ChecksumMismatch {
        /// Checksum declared in the header.
        expected: u64,
        /// Checksum computed over the payload bytes.
        actual: u64,
    },
    /// Strict JSON parser rejected the payload at a specific byte offset.
    Parse {
        /// 0-based byte offset within the JSON payload.
        offset: usize,
        /// Specific parse failure reason.
        kind: ParseErrorKind,
    },
    /// Schema or semantic validation of the save payload failed.
    Schema(SchemaErrorKind),
    /// An ID present during serialization had no entry in the supplied `Interner`.
    MissingVariableName {
        /// The ID that could not be resolved.
        id: Id,
    },
    /// Validation inside `vn-core` or `vn-state` rejected the restored snapshot.
    StateValidation {
        /// Underlying `vn_core::Error`.
        source: vn_core::Error,
    },
    /// A migration step failed to produce a valid upgraded payload.
    MigrationFailed {
        /// Source format version.
        from_version: u32,
        /// Target format version.
        to_version: u32,
        /// Underlying error returned by the migration step.
        source: Box<SaveError>,
    },
    /// Attempted to save with a generation less than or equal to the newest valid save.
    GenerationRegression {
        /// Target slot or profile.
        target: SlotTarget,
        /// Generation provided by the caller.
        provided: u64,
        /// Newest valid existing generation on disk.
        existing: u64,
    },
    /// Next generation calculation would overflow `u64::MAX`.
    GenerationOverflow {
        /// Target slot or profile.
        target: SlotTarget,
    },
    /// Neither primary nor backup save file exists for the requested target.
    NotFound {
        /// Target slot or profile.
        target: SlotTarget,
    },
    /// Both primary and backup save files exist and both failed validation.
    BothSlotsCorrupt {
        /// Target slot or profile.
        target: SlotTarget,
        /// Error from validating the primary file.
        primary: Box<SaveError>,
        /// Error from validating the backup file.
        backup: Box<SaveError>,
    },
}

/// Crate-wide result alias using [`SaveError`].
pub type Result<T> = std::result::Result<T, SaveError>;

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io {
                path,
                operation,
                source,
            } => write!(f, "I/O error during {operation} on {:?}: {source}", path),
            Self::InputTooLarge { size, limit } => {
                write!(f, "save input size {size} bytes exceeds limit of {limit} bytes")
            }
            Self::InvalidUtf8 { source } => write!(f, "save file is not valid UTF-8: {source}"),
            Self::InvalidHeader { reason } => write!(f, "invalid save envelope header: {reason}"),
            Self::UnsupportedVersion { version, current } => write!(
                f,
                "unsupported save format version v{version} (current is v{current})"
            ),
            Self::UnsupportedKind { found } => {
                write!(f, "unsupported save kind {found:?}")
            }
            Self::UnexpectedKind { expected, found } => {
                write!(f, "unexpected save kind: expected {expected:?}, found {found:?}")
            }
            Self::ChecksumMismatch { expected, actual } => write!(
                f,
                "payload FNV-1a checksum mismatch: expected {expected:016x}, actual {actual:016x}"
            ),
            Self::Parse { offset, kind } => {
                write!(f, "JSON parse error at payload byte {offset}: {kind}")
            }
            Self::Schema(kind) => write!(f, "save schema error: {kind}"),
            Self::MissingVariableName { id } => write!(
                f,
                "cannot serialize {id}: missing name in Interner"
            ),
            Self::StateValidation { source } => {
                write!(f, "state validation error: {source}")
            }
            Self::MigrationFailed {
                from_version,
                to_version,
                source,
            } => write!(
                f,
                "migration v{from_version} -> v{to_version} failed: {source}"
            ),
            Self::GenerationRegression {
                target,
                provided,
                existing,
            } => write!(
                f,
                "generation regression for {target}: provided {provided} <= existing {existing}"
            ),
            Self::GenerationOverflow { target } => {
                write!(f, "generation counter overflow for {target}")
            }
            Self::NotFound { target } => write!(f, "no save file found for {target}"),
            Self::BothSlotsCorrupt {
                target,
                primary,
                backup,
            } => write!(
                f,
                "both primary and backup saves for {target} are corrupt (primary: {primary}; backup: {backup})"
            ),
        }
    }
}

impl std::error::Error for SaveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::InvalidUtf8 { source } => Some(source),
            Self::StateValidation { source } => Some(source),
            Self::MigrationFailed { source, .. } => Some(source.as_ref()),
            Self::BothSlotsCorrupt { primary, .. } => Some(primary.as_ref()),
            _ => None,
        }
    }
}
