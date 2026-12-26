//! Structured typed errors with `std::error::Error::source()` chaining and phase context.

use std::fmt;

use vn_core::Id;

use crate::host::ArgKind;
use crate::types::Mode;

/// Execution phase in which a [`RuntimeError`] occurred.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepPhase {
    /// Engine construction and cross-catalog startup validation.
    Startup,
    /// Mode legality verification before executing a command.
    ModeCheck,
    /// Story virtual machine advancement (`vn-story`).
    StoryAdvance,
    /// Direct management command execution (`vn-actor`/`vn-world`/`vn-sim`).
    Management,
    /// Dispatch of story-emitted host commands.
    HostDispatch,
    /// World trigger condition evaluation (`vn-world`).
    TriggerEval,
    /// Dispatch of commands emitted by fired world triggers.
    TriggerDispatch,
    /// Post-step achievement evaluation and reward granting.
    AchievementEval,
    /// Minigame session entry and factory construction.
    MinigameStart,
    /// Minigame input step execution.
    MinigameStep,
    /// Application of a finished minigame's outcome.
    MinigameOutcome,
    /// Persisting run or profile data (`vn-save`).
    Save,
    /// Loading and validating saved run or profile data (`vn-save`).
    Load,
    /// Paired undo/redo rollback operation.
    Rollback,
    /// Initializing a fresh run (`new_game`).
    NewGame,
    /// Pure read-only query (e.g. presence join).
    Query,
}

impl fmt::Display for StepPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Startup => "startup",
            Self::ModeCheck => "mode-check",
            Self::StoryAdvance => "story-advance",
            Self::Management => "management",
            Self::HostDispatch => "host-dispatch",
            Self::TriggerEval => "trigger-eval",
            Self::TriggerDispatch => "trigger-dispatch",
            Self::AchievementEval => "achievement-eval",
            Self::MinigameStart => "minigame-start",
            Self::MinigameStep => "minigame-step",
            Self::MinigameOutcome => "minigame-outcome",
            Self::Save => "save",
            Self::Load => "load",
            Self::Rollback => "rollback",
            Self::NewGame => "new-game",
            Self::Query => "query",
        };
        f.write_str(label)
    }
}

/// Identifies which catalog owns a `GameState` variable during startup collision reporting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarCatalogOwner {
    /// Variable owned by `vn-actor`.
    Actor(vn_actor::VarOwner),
    /// Variable owned by `vn-world`.
    World(vn_world::VarOwner),
    /// Variable owned by `vn-sim`.
    Sim(vn_sim::VarOwner),
}

impl fmt::Display for VarCatalogOwner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Actor(owner) => write!(f, "actor({owner})"),
            Self::World(owner) => write!(f, "world({owner})"),
            Self::Sim(owner) => write!(f, "sim({owner})"),
        }
    }
}

/// Identifies which subsystem referenced an undeclared condition variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConditionOwner {
    /// A `vn-world` exit or trigger condition.
    World,
    /// A `vn-sim` shop entry condition.
    Sim,
    /// A specific achievement's unlock condition.
    Achievement(Id),
    /// A story program expression or condition.
    Story,
}

impl fmt::Display for ConditionOwner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::World => f.write_str("world"),
            Self::Sim => f.write_str("sim"),
            Self::Achievement(id) => write!(f, "achievement({})", id.raw()),
            Self::Story => f.write_str("story"),
        }
    }
}

/// Individual cross-catalog or configuration defect collected at startup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupIssue {
    /// An [`crate::EngineConfig`] field was outside valid bounds.
    InvalidConfig {
        /// Configuration field name.
        field: &'static str,
        /// Reason the value is invalid.
        reason: &'static str,
    },
    /// An [`Id::INVALID`] (`0`) appeared in bundle definitions.
    InvalidId {
        /// Context where `Id::INVALID` appeared.
        context: &'static str,
        /// Field name.
        field: &'static str,
    },
    /// Two catalogs declared ownership of the same `GameState` variable ID.
    OwnedVarCollision {
        /// Colliding variable ID.
        var: Id,
        /// First catalog owner.
        first: VarCatalogOwner,
        /// Second catalog owner.
        second: VarCatalogOwner,
    },
    /// The story program directly writes (`Set` / `AddVar`) a catalog-owned variable.
    StoryWritesOwnedVar {
        /// Catalog-owned variable ID written by the story program.
        var: Id,
        /// Catalog owning the variable.
        owner: VarCatalogOwner,
    },
    /// A condition expression referenced a variable not owned by any catalog,
    /// not referenced by the story program, and not listed in `external_vars`.
    UndeclaredConditionVar {
        /// Undeclared variable ID.
        var: Id,
        /// Subsystem whose expression referenced `var`.
        owner: ConditionOwner,
    },
    /// A host effect declared in `required_effects` was not registered in `HostRegistry`.
    MissingRequiredEffect {
        /// Missing host effect ID.
        effect: Id,
    },
    /// A world schedule entry referenced an actor ID absent from `ActorCatalog`.
    UnknownScheduleActor {
        /// Missing actor ID.
        actor: Id,
    },
    /// A world trigger's `command` ID was not registered in `HostRegistry`.
    UnknownTriggerCommand {
        /// Owning trigger ID.
        trigger: Id,
        /// Unregistered command ID.
        command: Id,
    },
    /// A world trigger's `command` is registered, but requires a non-`None` argument
    /// (world triggers emit no argument payload).
    TriggerCommandRequiresArg {
        /// Owning trigger ID.
        trigger: Id,
        /// Registered command ID.
        command: Id,
        /// Argument schema declared by the handler.
        expected: ArgKind,
    },
    /// An actor's `default_location` is not defined in `WorldCatalog` (when locations are configured).
    UnknownActorDefaultLocation {
        /// Owning actor ID.
        actor: Id,
        /// Missing location ID.
        location: Id,
    },
    /// Two achievement definitions shared the same ID.
    DuplicateAchievementId {
        /// Duplicated achievement ID.
        achievement: Id,
    },
    /// An achievement reward referenced an unknown currency or item, or invalid amount/qty.
    InvalidAchievementReward {
        /// Owning achievement ID.
        achievement: Id,
        /// Underlying `vn-sim` error describing the invalid grant.
        reason: String,
    },
    /// A variable or program ID required for serialization has no name in the bundle `Interner`.
    MissingInternedName {
        /// Context where the uninterned ID was found.
        context: &'static str,
        /// Missing ID.
        id: Id,
    },
    /// A bundle-level capacity cap was exceeded.
    LimitExceeded {
        /// Name of the capped collection.
        kind: &'static str,
        /// Maximum permitted count.
        limit: usize,
        /// Actual count supplied.
        actual: usize,
    },
}

impl fmt::Display for StartupIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig { field, reason } => {
                write!(f, "invalid config `{field}`: {reason}")
            }
            Self::InvalidId { context, field } => {
                write!(f, "invalid zero ID in {context}.{field}")
            }
            Self::OwnedVarCollision { var, first, second } => {
                write!(
                    f,
                    "owned variable collision on id={}: claimed by {first} and {second}",
                    var.raw()
                )
            }
            Self::StoryWritesOwnedVar { var, owner } => {
                write!(
                    f,
                    "story program directly writes catalog-owned variable id={} (owned by {owner})",
                    var.raw()
                )
            }
            Self::UndeclaredConditionVar { var, owner } => {
                write!(
                    f,
                    "undeclared condition variable id={} referenced by {owner}",
                    var.raw()
                )
            }
            Self::MissingRequiredEffect { effect } => {
                write!(
                    f,
                    "required host effect id={} is not registered",
                    effect.raw()
                )
            }
            Self::UnknownScheduleActor { actor } => {
                write!(
                    f,
                    "world schedule references unknown actor id={}",
                    actor.raw()
                )
            }
            Self::UnknownTriggerCommand { trigger, command } => {
                write!(
                    f,
                    "trigger id={} references unregistered command id={}",
                    trigger.raw(),
                    command.raw()
                )
            }
            Self::TriggerCommandRequiresArg {
                trigger,
                command,
                expected,
            } => {
                write!(
                    f,
                    "trigger id={} command id={} requires argument {expected:?}, but triggers pass no arg",
                    trigger.raw(),
                    command.raw()
                )
            }
            Self::UnknownActorDefaultLocation { actor, location } => {
                write!(
                    f,
                    "actor id={} default_location id={} does not exist in world catalog",
                    actor.raw(),
                    location.raw()
                )
            }
            Self::DuplicateAchievementId { achievement } => {
                write!(f, "duplicate achievement id={}", achievement.raw())
            }
            Self::InvalidAchievementReward {
                achievement,
                reason,
            } => {
                write!(
                    f,
                    "achievement id={} has invalid reward: {reason}",
                    achievement.raw()
                )
            }
            Self::MissingInternedName { context, id } => {
                write!(
                    f,
                    "ID {} ({context}) is missing from bundle Interner",
                    id.raw()
                )
            }
            Self::LimitExceeded {
                kind,
                limit,
                actual,
            } => {
                write!(f, "{kind} count {actual} exceeds limit {limit}")
            }
        }
    }
}

/// Registration error returned by [`crate::HostRegistry`] and [`crate::MinigameRegistry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    /// An [`Id::INVALID`] (`0`) was passed as a registry key.
    InvalidId {
        /// Field name.
        field: &'static str,
    },
    /// A host effect ID was already registered.
    DuplicateEffect {
        /// Duplicated effect ID.
        effect: Id,
    },
    /// A minigame ID was already registered.
    DuplicateMinigame {
        /// Duplicated minigame ID.
        id: Id,
    },
    /// Registry capacity limit was reached.
    LimitExceeded {
        /// Name of the capped registry.
        kind: &'static str,
        /// Configured cap.
        limit: usize,
    },
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId { field } => write!(f, "invalid zero ID for {field}"),
            Self::DuplicateEffect { effect } => {
                write!(f, "host effect id={} is already registered", effect.raw())
            }
            Self::DuplicateMinigame { id } => {
                write!(f, "minigame id={} is already registered", id.raw())
            }
            Self::LimitExceeded { kind, limit } => {
                write!(f, "{kind} registry capacity limit ({limit}) exceeded")
            }
        }
    }
}

impl std::error::Error for RegistryError {}

/// Error returned by a [`crate::MinigameFactory`] or [`crate::MinigameSession`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MinigameError {
    /// Entry parameters supplied to the factory were invalid or missing.
    InvalidParams {
        /// Human-readable description.
        reason: String,
    },
    /// An input event was rejected by the minigame session.
    InvalidInput {
        /// Human-readable description.
        reason: String,
    },
    /// Internal deterministic failure inside the minigame module.
    Internal {
        /// Human-readable description.
        reason: String,
    },
}

impl fmt::Display for MinigameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidParams { reason } => write!(f, "invalid minigame params: {reason}"),
            Self::InvalidInput { reason } => write!(f, "invalid minigame input: {reason}"),
            Self::Internal { reason } => write!(f, "minigame internal error: {reason}"),
        }
    }
}

impl std::error::Error for MinigameError {}

/// Which minigame budget cap was exceeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MinigameBudgetKind {
    /// Per-step self-reported work units exceeded `minigame_step_budget`.
    WorkUnitsPerStep,
    /// Total input steps in the session exceeded `minigame_max_steps`.
    TotalSessionSteps,
    /// Cumulative logical tick duration exceeded the configured or spec `max_duration_ms`.
    MaxDurationMs,
}

/// Unified typed error returned by [`crate::Engine`] construction, stepping, and queries.
#[derive(Debug)]
pub enum RuntimeError {
    /// One or more cross-catalog or configuration defects were detected at startup.
    StartupValidation {
        /// All collected startup issues in deterministic order.
        issues: Vec<StartupIssue>,
    },
    /// Command is not permitted in the engine's current [`Mode`].
    IllegalInMode {
        /// Static command name.
        command: &'static str,
        /// Active engine mode when the command was rejected.
        mode: Mode,
    },
    /// Invalid argument supplied to a host handler or command.
    InvalidArgument {
        /// Execution phase.
        phase: StepPhase,
        /// Optional host effect ID.
        effect: Option<Id>,
        /// Human-readable description.
        reason: String,
    },
    /// A host command referenced an effect ID not present in [`crate::HostRegistry`].
    UnknownHostEffect {
        /// Execution phase.
        phase: StepPhase,
        /// Unregistered host effect ID.
        effect: Id,
    },
    /// A host command's evaluated argument did not match the handler's declared [`ArgKind`].
    HostArgTypeMismatch {
        /// Execution phase.
        phase: StepPhase,
        /// Host effect ID.
        effect: Id,
        /// Expected argument schema.
        expected: ArgKind,
        /// Actual value type name (`None` if no argument was supplied).
        found: Option<&'static str>,
    },
    /// Total dispatched host commands in a single step exceeded `max_commands_per_step`.
    CommandCapExceeded {
        /// Execution phase where the cap was exceeded.
        phase: StepPhase,
        /// Configured cap.
        limit: usize,
        /// Attempted command count.
        attempted: usize,
    },
    /// Requested minigame ID is not registered in [`crate::MinigameRegistry`].
    UnknownMinigame {
        /// Unregistered minigame ID.
        id: Id,
    },
    /// A minigame factory or session returned a [`MinigameError`].
    MinigameFailed {
        /// Minigame ID.
        minigame: Id,
        /// Execution phase.
        phase: StepPhase,
        /// Underlying minigame error.
        source: MinigameError,
    },
    /// A minigame session exceeded its configured step or work-unit budget and was aborted.
    MinigameBudgetExceeded {
        /// Minigame ID.
        minigame: Id,
        /// Which budget limit was exceeded.
        kind: MinigameBudgetKind,
        /// Configured limit.
        limit: u64,
        /// Actual observed value.
        actual: u64,
    },
    /// A minigame outcome attempted to write a variable that is unknown or owned by a catalog.
    MinigameOutcomeForbiddenVar {
        /// Minigame ID.
        minigame: Id,
        /// Forbidden variable ID.
        var: Id,
    },
    /// A registered host command handler panicked during dispatch.
    ///
    /// Note: `catch_unwind` recovery only protects builds compiled with `panic = "unwind"`;
    /// `panic = "abort"` builds cannot be protected this way.
    HostHandlerPanicked {
        /// Execution phase.
        phase: StepPhase,
        /// Host effect ID whose handler panicked.
        effect: Id,
        /// Panic message extracted from the panic payload.
        message: String,
    },
    /// A registered minigame factory or session panicked during execution.
    ///
    /// Note: `catch_unwind` recovery only protects builds compiled with `panic = "unwind"`;
    /// `panic = "abort"` builds cannot be protected this way.
    MinigamePanicked {
        /// Minigame ID whose factory or session panicked.
        minigame: Id,
        /// Execution phase (`MinigameStart` or `MinigameStep`).
        phase: StepPhase,
        /// Panic message extracted from the panic payload.
        message: String,
    },
    /// Save or load was requested without an attached [`vn_save::SaveStore`].
    SaveStoreNotConfigured,
    /// Attempted to persist the profile over an existing on-disk profile without
    /// calling [`crate::Engine::load_profile`] first.
    ProfileNotLoaded,
    /// A loaded save contained a variable name absent from the engine's `Interner`.
    ForeignSaveVariable {
        /// Foreign variable name found in the save.
        name: String,
    },
    /// A loaded run save contained a variable ID outside this game's known variable set.
    UnknownSaveVariable {
        /// Unexpected variable ID.
        var: Id,
    },
    /// A loaded save failed cross-catalog `validate_state` checks.
    SaveStateValidationFailed {
        /// Issues reported by `ActorCatalog::validate_state`.
        actor_issues: Vec<vn_actor::ActorError>,
        /// Issues reported by `WorldCatalog::validate_state`.
        world_issues: Vec<vn_world::WorldError>,
        /// Issues reported by `SimCatalog::validate_state`.
        sim_issues: Vec<vn_sim::SimError>,
    },
    /// Loaded `GameState` scene/anchor did not match the loaded `Program` or `StorySnapshot`.
    SaveStoryStateMismatch {
        /// Static description of the mismatch.
        reason: &'static str,
    },
    /// `Undo` was requested with an empty undo stack (and no active minigame to abort).
    NothingToUndo,
    /// `Redo` was requested with an empty redo stack.
    NothingToRedo,
    /// Wrapped [`vn_core::Error`] with phase and context.
    Core {
        /// Execution phase.
        phase: StepPhase,
        /// Static context label.
        context: &'static str,
        /// Underlying `vn-core` error.
        source: vn_core::Error,
    },
    /// Wrapped [`vn_story::StoryError`] with phase context.
    Story {
        /// Execution phase.
        phase: StepPhase,
        /// Underlying `vn-story` error.
        source: vn_story::StoryError,
    },
    /// Wrapped [`vn_save::SaveError`] with phase context.
    Save {
        /// Execution phase.
        phase: StepPhase,
        /// Underlying `vn-save` error.
        source: vn_save::SaveError,
    },
    /// Wrapped [`vn_actor::ActorError`] with phase and optional host effect context.
    Actor {
        /// Execution phase.
        phase: StepPhase,
        /// Optional host effect ID.
        effect: Option<Id>,
        /// Underlying `vn-actor` error.
        source: vn_actor::ActorError,
    },
    /// Wrapped [`vn_world::WorldError`] with phase and optional host effect context.
    World {
        /// Execution phase.
        phase: StepPhase,
        /// Optional host effect ID.
        effect: Option<Id>,
        /// Underlying `vn-world` error.
        source: vn_world::WorldError,
    },
    /// Wrapped [`vn_sim::SimError`] with phase and optional effect/achievement context.
    Sim {
        /// Execution phase.
        phase: StepPhase,
        /// Optional host effect ID.
        effect: Option<Id>,
        /// Optional achievement ID (when rewarding an achievement).
        achievement: Option<Id>,
        /// Underlying `vn-sim` error.
        source: vn_sim::SimError,
    },
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StartupValidation { issues } => {
                write!(
                    f,
                    "startup validation failed with {} issue(s)",
                    issues.len()
                )?;
                if let Some(first) = issues.first() {
                    write!(f, ": {first}")?;
                }
                Ok(())
            }
            Self::IllegalInMode { command, mode } => {
                write!(f, "command `{command}` is illegal in mode {mode:?}")
            }
            Self::InvalidArgument {
                phase,
                effect,
                reason,
            } => {
                if let Some(eff) = effect {
                    write!(
                        f,
                        "[{phase}] invalid argument for effect id={}: {reason}",
                        eff.raw()
                    )
                } else {
                    write!(f, "[{phase}] invalid argument: {reason}")
                }
            }
            Self::UnknownHostEffect { phase, effect } => {
                write!(f, "[{phase}] unknown host effect id={}", effect.raw())
            }
            Self::HostArgTypeMismatch {
                phase,
                effect,
                expected,
                found,
            } => {
                write!(
                    f,
                    "[{phase}] host effect id={} expected arg {expected:?}, found {}",
                    effect.raw(),
                    found.unwrap_or("None")
                )
            }
            Self::CommandCapExceeded {
                phase,
                limit,
                attempted,
            } => {
                write!(
                    f,
                    "[{phase}] dispatched commands ({attempted}) exceeded per-step cap ({limit})"
                )
            }
            Self::UnknownMinigame { id } => write!(f, "unknown minigame id={}", id.raw()),
            Self::MinigameFailed {
                minigame,
                phase,
                source,
            } => {
                write!(
                    f,
                    "[{phase}] minigame id={} failed: {source}",
                    minigame.raw()
                )
            }
            Self::MinigameBudgetExceeded {
                minigame,
                kind,
                limit,
                actual,
            } => {
                write!(
                    f,
                    "minigame id={} exceeded {kind:?} budget ({actual} > {limit})",
                    minigame.raw()
                )
            }
            Self::MinigameOutcomeForbiddenVar { minigame, var } => {
                write!(
                    f,
                    "minigame id={} outcome attempted to write forbidden variable id={}",
                    minigame.raw(),
                    var.raw()
                )
            }
            Self::HostHandlerPanicked {
                phase,
                effect,
                message,
            } => write!(
                f,
                "[{phase}] host handler for effect id={} panicked: {message}",
                effect.raw()
            ),
            Self::MinigamePanicked {
                minigame,
                phase,
                message,
            } => write!(
                f,
                "[{phase}] minigame id={} panicked: {message}",
                minigame.raw()
            ),
            Self::SaveStoreNotConfigured => f.write_str("save store is not configured"),
            Self::ProfileNotLoaded => {
                f.write_str("cannot overwrite existing on-disk profile before calling load_profile")
            }
            Self::ForeignSaveVariable { name } => {
                write!(f, "save contains foreign variable name `{name}`")
            }
            Self::UnknownSaveVariable { var } => {
                write!(
                    f,
                    "save contains variable id={} outside known content variables",
                    var.raw()
                )
            }
            Self::SaveStateValidationFailed {
                actor_issues,
                world_issues,
                sim_issues,
            } => {
                write!(
                    f,
                    "loaded save failed state validation (actor={}, world={}, sim={})",
                    actor_issues.len(),
                    world_issues.len(),
                    sim_issues.len()
                )
            }
            Self::SaveStoryStateMismatch { reason } => {
                write!(f, "loaded save story/state mismatch: {reason}")
            }
            Self::NothingToUndo => f.write_str("nothing to undo"),
            Self::NothingToRedo => f.write_str("nothing to redo"),
            Self::Core {
                phase,
                context,
                source,
            } => write!(f, "[{phase}] core error ({context}): {source}"),
            Self::Story { phase, source } => write!(f, "[{phase}] story error: {source}"),
            Self::Save { phase, source } => write!(f, "[{phase}] save error: {source}"),
            Self::Actor {
                phase,
                effect,
                source,
            } => {
                if let Some(eff) = effect {
                    write!(
                        f,
                        "[{phase}] actor error in effect id={}: {source}",
                        eff.raw()
                    )
                } else {
                    write!(f, "[{phase}] actor error: {source}")
                }
            }
            Self::World {
                phase,
                effect,
                source,
            } => {
                if let Some(eff) = effect {
                    write!(
                        f,
                        "[{phase}] world error in effect id={}: {source}",
                        eff.raw()
                    )
                } else {
                    write!(f, "[{phase}] world error: {source}")
                }
            }
            Self::Sim {
                phase,
                effect,
                achievement,
                source,
            } => match (effect, achievement) {
                (Some(eff), _) => write!(
                    f,
                    "[{phase}] sim error in effect id={}: {source}",
                    eff.raw()
                ),
                (None, Some(ach)) => write!(
                    f,
                    "[{phase}] sim error in achievement id={}: {source}",
                    ach.raw()
                ),
                (None, None) => write!(f, "[{phase}] sim error: {source}"),
            },
        }
    }
}

impl std::error::Error for RuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::MinigameFailed { source, .. } => Some(source),
            Self::Core { source, .. } => Some(source),
            Self::Story { source, .. } => Some(source),
            Self::Save { source, .. } => Some(source),
            Self::Actor { source, .. } => Some(source),
            Self::World { source, .. } => Some(source),
            Self::Sim { source, .. } => Some(source),
            _ => None,
        }
    }
}
