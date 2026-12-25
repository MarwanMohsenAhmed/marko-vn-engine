//! vn-core — the foundation library of our own visual-novel engine
//! (architecture v2, `docs/engine-architecture-v2.md`).
//!
//! The engine does not know any specific game. vn-core knows:
//! values, expressions, commands (no event bus), a day/phase clock, a seeded
//! RNG, and unified errors. Every sub-engine above it (story,
//! world, actor, economy, UI, media, save, i18n) depends only on
//! this crate; vn-runtime orchestrates explicitly between them.
//!
//! Zero external dependencies, by design: it must build for
//! Android (bionic, API 23 symbols only), Windows, and headless
//! tests with nothing but the Rust standard library.

pub mod clock;
pub mod command;
pub mod error;
pub mod expr;
pub mod rng;
pub mod value;

pub use clock::{Clock, Phase};
pub use error::{Error, Result};
pub use command::Effect;
pub use expr::{parse as parse_expr, Expr};
pub use rng::Rng;
pub use value::{Value, Variables};
