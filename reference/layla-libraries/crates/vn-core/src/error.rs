//! Unified engine errors (vn-core). No game-specific concepts live here.
//! Every failure surfaces as one of these so shells can show an
//! error screen instead of crashing silently.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A label was defined twice in one program.
    DuplicateLabel(String),
    /// A jump/call/menu target names a label that does not exist.
    UnknownLabel(String),
    /// An expression read a variable that was never set.
    UnknownVariable(String),
    /// An operation received a value of the wrong type.
    TypeMismatch { expected: &'static str, got: &'static str },
    /// Integer overflow in an expression (checked arithmetic).
    Overflow,
    /// A menu was reached but every option's condition was false.
    NoVisibleOptions,
    /// `advance` was given a choice index outside the visible options.
    InvalidChoice(usize),
    /// `advance` input did not match the current frame
    /// (e.g. a choice while dialogue is showing, or no choice at a menu).
    UnexpectedInput(&'static str),
    /// Too many non-blocking instructions ran without reaching
    /// dialogue/a menu/the end — almost certainly an infinite loop.
    StepLimitExceeded(usize),
    /// The program has already ended; restart or load a save instead.
    Ended,
    /// A menu instruction with zero options.
    EmptyMenu,
    /// Save data declares a format version this build cannot read.
    UnsupportedSaveVersion(i64),
    /// Save data belongs to a different program id.
    SaveProgramMismatch { expected: String, got: String },
    /// Save data is malformed or inconsistent with the program.
    InvalidSave(String),
    /// Scene/program data fed to the loader is malformed.
    InvalidProgram(String),
    /// An expression or data text failed to parse.
    Parse(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::DuplicateLabel(l) => write!(f, "duplicate label: {l}"),
            Error::UnknownLabel(l) => write!(f, "unknown label: {l}"),
            Error::UnknownVariable(v) => write!(f, "unknown variable: {v}"),
            Error::TypeMismatch { expected, got } => {
                write!(f, "type mismatch: expected {expected}, got {got}")
            }
            Error::Overflow => write!(f, "integer overflow"),
            Error::NoVisibleOptions => write!(f, "menu has no visible options"),
            Error::InvalidChoice(i) => write!(f, "invalid choice index: {i}"),
            Error::UnexpectedInput(what) => write!(f, "unexpected input: {what}"),
            Error::StepLimitExceeded(n) => {
                write!(f, "step limit exceeded ({n} instructions without blocking)")
            }
            Error::Ended => write!(f, "program has ended"),
            Error::EmptyMenu => write!(f, "menu has no options"),
            Error::UnsupportedSaveVersion(v) => write!(f, "unsupported save version: {v}"),
            Error::SaveProgramMismatch { expected, got } => {
                write!(f, "save is for program {got:?}, expected {expected:?}")
            }
            Error::InvalidSave(msg) => write!(f, "invalid save: {msg}"),
            Error::InvalidProgram(msg) => write!(f, "invalid program: {msg}"),
            Error::Parse(msg) => write!(f, "parse error: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
