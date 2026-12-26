//! `vn-state` — Unified deterministic simulation state, persistent profile,
//! atomic rollback, and primitive snapshot DTOs for the Marko VN Engine.
//!
//! This crate depends only on `vn-core` (and `std`) and provides:
//! - [`state`]: [`GameState`] holding variables, [`vn_core::Clock`], [`vn_core::Rng`],
//!   and stable story position IDs (`scene`, `anchor`), implementing [`vn_core::VarLookup`]
//!   and deterministic [`GameState::state_hash`].
//! - [`profile`]: [`PersistentProfile`] holding monotonic cross-run facts (seen anchors,
//!   achievements, persistent variables, completed playthroughs) that are **never** touched
//!   by rollback.
//! - [`rollback`]: [`Rollback`] ring buffer and redo stack for atomic `GameState` undo/redo.
//! - [`snapshot`]: Plain-data [`GameStateSnapshot`] and [`PersistentProfileSnapshot`] DTOs
//!   with hostile-input validation for downstream save layers (`vn-save`).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod profile;
pub mod rollback;
pub mod snapshot;
pub mod stage;
pub mod state;

pub use crate::profile::PersistentProfile;
pub use crate::rollback::{
    Rollback, DEFAULT_ROLLBACK_CAPACITY, MAX_ROLLBACK_CAPACITY, MIN_ROLLBACK_CAPACITY,
};
pub use crate::snapshot::{
    GameStateSnapshot, PersistentProfileSnapshot, StageActorSnapshot, StageStateSnapshot,
};
pub use crate::stage::{StageActor, StageState};
pub use crate::state::GameState;
