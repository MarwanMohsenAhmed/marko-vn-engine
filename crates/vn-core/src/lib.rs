//! `vn-core` — Deterministic core primitives and pure expression engine for the
//! Marko VN Engine.
//!
//! This crate is `std`-only with zero external dependencies and provides:
//! - [`error`]: Unified [`Error`], [`Span`], [`LimitKind`], and [`Result`] types.
//! - [`id`]: Deterministic 1-based [`Id`] handles and [`Interner`].
//! - [`value`]: Strictly typed [`Value`], [`FiniteF64`], exact numeric comparison,
//!   and platform-independent [`StateHasher`].
//! - [`rng`]: Deterministic `SplitMix64` + `xoshiro256**` [`Rng`] with save/restore
//!   and unbiased integer range/permille helpers.
//! - [`clock`]: Logical elapsed-minute [`Clock`] with checked arithmetic.
//! - [`expr`]: Pure compiled expression AST ([`Expr`]), [`ParseLimits`], and
//!   [`VarLookup`] for story conditions and management formulas.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod clock;
pub mod error;
pub mod expr;
pub mod id;
pub mod rng;
pub mod value;

pub use crate::clock::{Clock, MINUTES_PER_DAY, MINUTES_PER_HOUR};
pub use crate::error::{Error, LimitKind, Result, Span};
pub use crate::expr::{
    BinOp, BuiltinFn, Expr, Node, NodeId, NodeKind, ParseLimits, UnaryOp, VarLookup,
};
pub use crate::id::{Id, Interner};
pub use crate::rng::Rng;
pub use crate::value::{FiniteF64, StateHasher, Value};
