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
//!   `StoryMachine`, `PersistentProfile`, `Mode`, and dialogue backlog bit-identically.
//! - **Fail-fast startup validation**: cross-catalog owned-variable disjointness,
//!   owned-variable write protection rejecting direct story `Set`/`AddVar` on
//!   catalog variables, strict read/write variable declaration checks, required
//!   host effect verification, schedule actor existence, trigger command arity,
//!   actor default locations, achievement reward checks, and `Interner` completeness.
//! - **Host-command registry** ([`HostRegistry`], [`host::builtin`],
//!   [`host::std_builtin`]): typed single-arg and named multi-arg schemas
//!   ([`ArgKind`]), `Send` handlers, sub-engine built-ins, and canonical `std.*`
//!   multi-argument builtins.
//! - **Modes & Layer-2 minigame contract** ([`Mode`], [`MinigameRegistry`],
//!   [`MinigameSpec`], [`MinigameSession`], [`MinigameFactory`]): automatic
//!   `FrameKind::MinigameRequest` entry, deterministic RNG forking ([`fork_rng`]),
//!   logical `Tick { dt_ms }`, cooperative work-unit, step, and duration budgets,
//!   pre-entry rollback boundary, and validated outcome application.
//! - **Stage tracking & dialogue backlog**: `StageState` tracked in `GameState`
//!   with deterministic restore cues (`bg`/`actors`/`audio`) on `Undo`, `Redo`,
//!   and `Load`; 100-entry dialogue backlog ring synchronized with rollback.
//! - **Presence join** ([`Engine::effective_location`], [`Engine::actors_present`]):
//!   pure query joining `vn-world` schedules with `vn-actor` placements under
//!   [`PresencePolicy`].
//! - **Save/load & paired rollback**: monotonic generation counters via `vn-save`,
//!   [`LoadPolicy`] (`Strict` / `PatchCompatible` + [`EngineEvent::ProgramPatched`]),
//!   trial-interner foreign-variable rejection, cross-catalog `validate_state` on
//!   load, and lockstep `GameState` + `StorySnapshot` + `Frame` + `BacklogEntry` undo/redo.
//!
//! # Native Shell / FFI Ownership Contract
//! - [`Engine`] is `Send` and `!Sync`; all stepping takes `&mut self`.
//! - Native shells (Java Android via JNI, Rust Win32 via FFI) own the thread
//!   driving [`Engine`] and MUST wrap FFI entry points with
//!   `std::panic::catch_unwind` — though `vn-runtime` itself is designed never to
//!   panic on hostile content, state, or commands.
//! - All commands ([`EngineCommand`]), outputs ([`EngineOutput`]), events
//!   ([`EngineEvent`]), backlog entries ([`BacklogEntry`]), and queries
//!   ([`ActorPresence`]) are plain `Send` data with no references into [`Engine`] internals.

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
    AchievementRewardPolicy, CheckpointPolicy, EngineConfig, LoadPolicy, PresencePolicy,
    AUTOSAVE_SLOT, DEFAULT_BACKLOG_CAPACITY, DEFAULT_MAX_COMMANDS_PER_STEP,
    DEFAULT_MINIGAME_MAX_STEPS, DEFAULT_MINIGAME_STEP_BUDGET, MAX_ACHIEVEMENTS,
    MAX_BACKLOG_CAPACITY, MAX_COMMANDS_PER_STEP_CAP, MAX_HOST_HANDLERS, MAX_MINIGAMES,
    VOICE_CHANNEL_NAME,
};
pub use crate::engine::Engine;
pub use crate::error::{
    ConditionOwner, MinigameBudgetKind, MinigameError, RegistryError, RuntimeError, StartupIssue,
    StepPhase, VarCatalogOwner,
};
pub use crate::host::{decode_id, ArgKind, HostContext, HostHandler, HostRegistry};
pub use crate::minigame::{
    fork_rng, MinigameFactory, MinigameFrame, MinigameInput, MinigameOutcome, MinigameRegistry,
    MinigameSession, MinigameSpec, MinigameStatus, MinigameStep, PointerAction,
};
pub use crate::types::{
    AchievementDef, ActorPresence, BacklogEntry, DeferredRewardReason, EngineCommand, EngineEvent,
    EngineOutput, Mode,
};
