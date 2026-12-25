//! Error types and source spans for `vn-core`.

use std::fmt;

use crate::id::Id;

/// A half-open byte range `[start, end)` within an expression source string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    /// Inclusive start byte offset.
    pub start: usize,
    /// Exclusive end byte offset.
    pub end: usize,
}

impl Span {
    /// Creates a new byte span `[start, end)`.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// Creates a zero-width span at `pos`.
    #[must_use]
    pub const fn point(pos: usize) -> Self {
        Self {
            start: pos,
            end: pos,
        }
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..{}", self.start, self.end)
    }
}

/// Identifies which safety limit was exceeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LimitKind {
    /// Expression source length in bytes exceeded the configured maximum.
    SourceLength,
    /// Expression AST node count exceeded the configured maximum.
    AstNodes,
    /// Expression nesting depth exceeded the configured maximum.
    NestingDepth,
    /// Interner capacity exceeded `u32::MAX`.
    InternerCapacity,
}

impl fmt::Display for LimitKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceLength => f.write_str("source length"),
            Self::AstNodes => f.write_str("AST node count"),
            Self::NestingDepth => f.write_str("nesting depth"),
            Self::InternerCapacity => f.write_str("interner capacity"),
        }
    }
}

/// Unified error type for all fallible operations in `vn-core`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Syntax or static validation error while parsing an expression.
    Parse {
        /// Byte span in the expression source where the error occurred.
        span: Span,
        /// Human-readable error message for content authors.
        message: String,
    },
    /// A variable referenced by an expression was not found during evaluation.
    UnknownVariable {
        /// The interned identifier that failed lookup.
        id: Id,
    },
    /// An operation received a value of an incompatible type.
    TypeMismatch {
        /// Description of the expected type(s).
        expected: &'static str,
        /// Description of the actual type encountered.
        found: &'static str,
        /// Context describing the operation or construct.
        context: &'static str,
    },
    /// Division or remainder by zero.
    DivisionByZero,
    /// Checked integer arithmetic overflowed or underflowed.
    IntegerOverflow,
    /// A floating-point value was NaN or infinite.
    NonFiniteFloat,
    /// A safety or capacity limit was exceeded.
    LimitExceeded {
        /// Which limit was exceeded.
        kind: LimitKind,
        /// The configured maximum value.
        limit: usize,
        /// Optional byte span when triggered during parsing.
        span: Option<Span>,
    },
    /// An invalid argument, range, or serialized state was supplied.
    InvalidArgument {
        /// Human-readable description of why the argument is invalid.
        message: String,
    },
}

/// Crate-wide result alias using [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse { span, message } => {
                write!(f, "parse error at bytes {span}: {message}")
            }
            Self::UnknownVariable { id } => {
                write!(f, "unknown variable with id {}", id.raw())
            }
            Self::TypeMismatch {
                expected,
                found,
                context,
            } => {
                write!(
                    f,
                    "type mismatch in {context}: expected {expected}, found {found}"
                )
            }
            Self::DivisionByZero => f.write_str("division by zero"),
            Self::IntegerOverflow => f.write_str("integer overflow"),
            Self::NonFiniteFloat => {
                f.write_str("non-finite floating-point value (NaN or infinity)")
            }
            Self::LimitExceeded { kind, limit, span } => match span {
                Some(s) => write!(f, "{kind} limit of {limit} exceeded at bytes {s}"),
                None => write!(f, "{kind} limit of {limit} exceeded"),
            },
            Self::InvalidArgument { message } => write!(f, "invalid argument: {message}"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_formats_all_variants() {
        let cases = [
            Error::Parse {
                span: Span::new(2, 5),
                message: "unexpected token".to_string(),
            },
            Error::UnknownVariable {
                id: Id::from_raw(7).unwrap(),
            },
            Error::TypeMismatch {
                expected: "Bool",
                found: "Int",
                context: "logical &&",
            },
            Error::DivisionByZero,
            Error::IntegerOverflow,
            Error::NonFiniteFloat,
            Error::LimitExceeded {
                kind: LimitKind::NestingDepth,
                limit: 64,
                span: Some(Span::new(64, 65)),
            },
            Error::LimitExceeded {
                kind: LimitKind::InternerCapacity,
                limit: u32::MAX as usize,
                span: None,
            },
            Error::InvalidArgument {
                message: "empty range".to_string(),
            },
        ];

        for err in cases {
            let rendered = err.to_string();
            assert!(!rendered.is_empty());
        }
    }
}
