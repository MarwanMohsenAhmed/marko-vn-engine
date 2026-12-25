//! `vn-runtime` — Deterministic headless orchestrator for the Marko VN Engine.
//!
//! This crate coordinates all seven core engine crates (`vn-core`, `vn-state`,
//! `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim`) with zero third-party
//! dependencies (`std` only) and no general Event Bus:
//!
//! - **Fixed-order atomic stepping** ([`Engine::step`]): pre-step snapshot →
//!   story advance / management command → host-command dispatch → single-pass
//!   world trigger evaluation & dispatch (capped) → achievement evaluation &
//!   rewarding → plain-data [`EngineOutput`]. Any failure rolls back `GameState`,
//!   `StoryMachine`, `PersistentProfile`, and `Mode` bit-identically.
//! - **Fail-fast startup validation**: cross-catalog owned-variable disjointness,
//!   condition variable declaration checks, required host effect verification,
//!   schedule actor existence, trigger command arity, actor default locations,
//!   achievement reward checks, and `Interner` completeness.
//! - **Host-command registry** ([`HostRegistry`], [`host::builtin`]): typed
//!   argument schemas ([`ArgKind`]), `Send` handlers, and sub-engine built-ins.
//! - **Modes & Layer-2 minigame contract** ([`Mode`], [`MinigameRegistry`],
//!   [`MinigameSession`], [`MinigameFactory`]): deterministic RNG forking
//!   ([`fork_rng`]), cooperative work-unit and step budgets, pre-entry rollback
//!   boundary, and validated outcome application.
//! - **Presence join** ([`Engine::effective_location`], [`Engine::actors_present`]):
//!   pure query joining `vn-world` schedules with `vn-actor` placements under
//!   [`PresencePolicy`].
//! - **Save/load & paired rollback**: monotonic generation counters via `vn-save`,
//!   trial-interner foreign-variable rejection, cross-catalog `validate_state` on
//!   load, and lockstep `GameState` + `StorySnapshot` + `Frame` undo/redo.
//!
//! # Native Shell / FFI Ownership Contract
//! - [`Engine`] is `Send` and `!Sync`; all stepping takes `&mut self`.
//! - Native shells (Java Android via JNI, Rust Win32 via FFI) own the thread
//!   driving [`Engine`] and MUST wrap FFI entry points with
//!   `std::panic::catch_unwind` — though `vn-runtime` itself is designed never to
//!   panic on hostile content, state, or commands.
//! - All commands ([`EngineCommand`]), outputs ([`EngineOutput`]), events
//!   ([`EngineEvent`]), and queries ([`ActorPresence`]) are plain `Send` data with
//!   no references into [`Engine`] internals.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod bundle;
pub mod config;
pub mod engine;
pub mod error;
pub mod host;
pub mod minigame;
mod rollback;
pub mod types;

pub use crate::bundle::{ContentBundle, ContentBundleBuilder};
pub use crate::config::{
    AchievementRewardPolicy, CheckpointPolicy, EngineConfig, PresencePolicy, AUTOSAVE_SLOT,
    DEFAULT_MAX_COMMANDS_PER_STEP, DEFAULT_MINIGAME_MAX_STEPS, DEFAULT_MINIGAME_STEP_BUDGET,
    MAX_ACHIEVEMENTS, MAX_COMMANDS_PER_STEP_CAP, MAX_HOST_HANDLERS, MAX_MINIGAMES,
};
pub use crate::engine::Engine;
pub use crate::error::{
    ConditionOwner, MinigameBudgetKind, MinigameError, RegistryError, RuntimeError, StartupIssue,
    StepPhase, VarCatalogOwner,
};
pub use crate::host::{decode_id, ArgKind, HostContext, HostHandler, HostRegistry};
pub use crate::minigame::{
    fork_rng, MinigameFactory, MinigameFrame, MinigameInput, MinigameOutcome, MinigameRegistry,
    MinigameSession, MinigameStatus, MinigameStep, PointerAction,
};
pub use crate::types::{
    AchievementDef, ActorPresence, DeferredRewardReason, EngineCommand, EngineEvent, EngineOutput,
    Mode,
};
