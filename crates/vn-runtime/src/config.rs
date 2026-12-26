//! Runtime configuration, policies, and explicit safety/capacity caps.

use vn_state::{DEFAULT_ROLLBACK_CAPACITY, MAX_ROLLBACK_CAPACITY, MIN_ROLLBACK_CAPACITY};
use vn_story::{DEFAULT_MAX_CALL_DEPTH, DEFAULT_STEP_LIMIT};

/// Default maximum total host commands dispatched in a single [`crate::Engine::step`]
/// (combining story-emitted host commands, trigger commands, and minigame outcome commands).
pub const DEFAULT_MAX_COMMANDS_PER_STEP: usize = 256;

/// Upper ceiling for configurable `max_commands_per_step`.
pub const MAX_COMMANDS_PER_STEP_CAP: usize = 4_096;

/// Default maximum self-reported work units a minigame may consume in a single input step.
pub const DEFAULT_MINIGAME_STEP_BUDGET: u32 = 1_000;

/// Default maximum total input steps permitted in a single minigame session.
pub const DEFAULT_MINIGAME_MAX_STEPS: u64 = 100_000;

/// Default capacity of the dialogue backlog ring buffer.
pub const DEFAULT_BACKLOG_CAPACITY: usize = 100;

/// Maximum configurable capacity of the dialogue backlog ring buffer.
pub const MAX_BACKLOG_CAPACITY: usize = 1_000;

/// Maximum number of achievement definitions permitted in a content bundle.
pub const MAX_ACHIEVEMENTS: usize = 1_024;

/// Maximum number of registered host-command handlers in a [`crate::HostRegistry`].
pub const MAX_HOST_HANDLERS: usize = 1_024;

/// Maximum number of registered minigame factories in a [`crate::MinigameRegistry`].
pub const MAX_MINIGAMES: usize = 256;

/// Conventional autosave slot index (`slot-0.sav`).
pub const AUTOSAVE_SLOT: u32 = 0;

/// Canonical interned channel name used when emitting voice cues for `Say` frames.
pub const VOICE_CHANNEL_NAME: &str = "voice";

/// Controls which commands record a paired rollback checkpoint.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheckpointPolicy {
    /// Every mutating step (story advances, management commands, and minigame entry)
    /// records a paired rollback checkpoint. Default.
    #[default]
    AllMutatingSteps,
    /// Only story-advancing steps (`Continue`, `Choose`) and minigame entry boundaries
    /// record rollback checkpoints; standalone management commands do not push new entries.
    StoryOnly,
}

/// Controls precedence when joining an actor's explicit placement (`vn-actor`)
/// with their world schedule (`vn-world`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PresencePolicy {
    /// Explicit placement wins when non-null (`Some(loc)`); `None` (`Value::Null`)
    /// falls through to the actor's active world schedule. Default.
    #[default]
    PlacementWinsWhenSet,
    /// Explicit placement always wins whenever the actor has a `location_var`,
    /// including `None` (treating explicit `Null` as "offstage / nowhere").
    /// Actors without a `location_var` still use their schedule.
    PlacementWins,
    /// Active world schedule wins when present (`Some(loc)`); otherwise falls back
    /// to the actor's explicit placement.
    ScheduleWins,
}

/// Controls behavior when an unlocked achievement's reward grant fails due to
/// inventory or currency capacity limits (`InventoryFull` / `CurrencyCapExceeded`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AchievementRewardPolicy {
    /// Defer the unlock and reward without failing the player's step; emit
    /// [`crate::EngineEvent::AchievementRewardDeferred`] and retry automatically
    /// on subsequent steps until space is available. Default.
    #[default]
    DeferOnRewardFailure,
    /// Treat a reward capacity failure as a fatal step error and roll back the
    /// entire step atomically.
    FailStepOnRewardFailure,
}

/// Controls how [`crate::Engine`] validates a saved [`vn_story::StorySnapshot`]
/// when the loaded [`vn_story::Program::content_hash`] differs from the save's hash.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LoadPolicy {
    /// Require an exact [`vn_story::Program::content_hash`] match. Default.
    #[default]
    Strict,
    /// Tolerate a changed `Program::content_hash` when program ID, active anchor,
    /// call-stack return nodes, locals, and catalog state invariants remain valid;
    /// emits [`crate::EngineEvent::ProgramPatched`] on hash mismatch.
    PatchCompatible,
}

/// Configuration for an [`crate::Engine`] instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    /// Which steps record paired rollback checkpoints.
    pub checkpoint_policy: CheckpointPolicy,
    /// Precedence policy for presence queries (`effective_location`, `actors_present`).
    pub presence_policy: PresencePolicy,
    /// Policy when an achievement's reward cannot fit in inventory or currency cap.
    pub achievement_reward_policy: AchievementRewardPolicy,
    /// Policy for loading saves whose `Program::content_hash` differs from the current program.
    pub load_policy: LoadPolicy,
    /// Maximum paired undo checkpoints retained (`MIN_ROLLBACK_CAPACITY..=MAX_ROLLBACK_CAPACITY`).
    pub rollback_capacity: usize,
    /// Maximum dialogue backlog entries retained in the ring buffer (`1..=MAX_BACKLOG_CAPACITY`).
    pub backlog_capacity: usize,
    /// Maximum story instructions executed in a single `StoryMachine::advance` call.
    pub story_step_limit: usize,
    /// Maximum story subroutine call-stack nesting depth.
    pub story_max_call_depth: usize,
    /// Maximum host commands dispatched in a single `Engine::step` call.
    pub max_commands_per_step: usize,
    /// Maximum self-reported work units per minigame step.
    pub minigame_step_budget: u32,
    /// Maximum total input steps per minigame session.
    pub minigame_max_steps: u64,
    /// Optional global cap on cumulative logical tick duration (ms) per minigame session.
    pub minigame_max_duration_ms: Option<u64>,
    /// When `true` (default), advancing past a voiced `Say` frame via `EngineCommand::Continue`
    /// emits `Cue::StopAudio` on the `"voice"` channel without affecting BGM or other channels.
    pub stop_voice_on_continue: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            checkpoint_policy: CheckpointPolicy::default(),
            presence_policy: PresencePolicy::default(),
            achievement_reward_policy: AchievementRewardPolicy::default(),
            load_policy: LoadPolicy::default(),
            rollback_capacity: DEFAULT_ROLLBACK_CAPACITY,
            backlog_capacity: DEFAULT_BACKLOG_CAPACITY,
            story_step_limit: DEFAULT_STEP_LIMIT,
            story_max_call_depth: DEFAULT_MAX_CALL_DEPTH,
            max_commands_per_step: DEFAULT_MAX_COMMANDS_PER_STEP,
            minigame_step_budget: DEFAULT_MINIGAME_STEP_BUDGET,
            minigame_max_steps: DEFAULT_MINIGAME_MAX_STEPS,
            minigame_max_duration_ms: None,
            stop_voice_on_continue: true,
        }
    }
}

impl EngineConfig {
    /// Validates all numeric bounds and returns any configuration issues.
    pub(crate) fn validate_bounds(&self) -> Vec<(&'static str, &'static str)> {
        let mut issues = Vec::new();
        if self.rollback_capacity < MIN_ROLLBACK_CAPACITY
            || self.rollback_capacity > MAX_ROLLBACK_CAPACITY
        {
            issues.push((
                "rollback_capacity",
                "must be within vn_state::MIN_ROLLBACK_CAPACITY..=MAX_ROLLBACK_CAPACITY",
            ));
        }
        if self.backlog_capacity == 0 || self.backlog_capacity > MAX_BACKLOG_CAPACITY {
            issues.push((
                "backlog_capacity",
                "must be within 1..=MAX_BACKLOG_CAPACITY",
            ));
        }
        if self.story_step_limit == 0 {
            issues.push(("story_step_limit", "must be >= 1"));
        }
        if self.story_max_call_depth == 0 {
            issues.push(("story_max_call_depth", "must be >= 1"));
        }
        if self.max_commands_per_step == 0 || self.max_commands_per_step > MAX_COMMANDS_PER_STEP_CAP
        {
            issues.push((
                "max_commands_per_step",
                "must be within 1..=MAX_COMMANDS_PER_STEP_CAP",
            ));
        }
        if self.minigame_step_budget == 0 {
            issues.push(("minigame_step_budget", "must be >= 1"));
        }
        if self.minigame_max_steps == 0 {
            issues.push(("minigame_max_steps", "must be >= 1"));
        }
        issues
    }
}
