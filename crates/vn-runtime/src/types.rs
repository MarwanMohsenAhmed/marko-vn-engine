//! Plain-data bridge types: modes, commands, events, outputs, backlog, achievements, and presence.

use std::collections::BTreeMap;

use vn_core::{Expr, Id, Value};
use vn_save::LoadSource;
use vn_sim::{
    BalanceOutcome, CountOutcome, CraftOutcome, Grant, GrantOutcome, LootOutcome, RestockOutcome,
    TradeLine, TransactionOutcome,
};
use vn_story::{Cue, Frame};
use vn_world::TravelOutcome;

use crate::minigame::{MinigameFrame, MinigameInput, MinigameOutcome};

/// Active execution mode of [`crate::Engine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Normal visual-novel story progression (`Continue`/`Choose` and management commands legal).
    Story,
    /// Management or overlay screen open over the story (`Continue`/`Choose` suspended).
    Screen(Id),
    /// Active headless minigame session (only minigame input, tick, undo/abort, load, and new-game legal).
    Minigame(Id),
}

/// One recorded dialogue or narration entry in the engine's backlog ring buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BacklogEntry {
    /// Stable story node [`Id`] of the `Say` frame.
    pub node: Id,
    /// Optional speaker [`Id`].
    pub speaker: Option<Id>,
    /// Optional portrait/face [`Id`].
    pub face: Option<Id>,
    /// Localization text key [`Id`].
    pub text: Id,
    /// Evaluated text interpolation arguments at the time the line was shown.
    pub text_args: BTreeMap<Id, Value>,
    /// Optional voice asset [`Id`].
    pub voice: Option<Id>,
}

/// Static achievement definition included in a [`crate::ContentBundle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AchievementDef {
    /// Unique achievement identifier (evaluated in ascending ID order).
    pub id: Id,
    /// Opaque i18n key for the achievement's display title.
    pub title_key: Id,
    /// Boolean unlock condition evaluated against [`vn_state::GameState`].
    pub condition: Expr,
    /// Optional economy reward bundle applied atomically via `vn-sim` on unlock.
    pub reward: Vec<Grant>,
}

/// Result of joining an actor's world schedule with their explicit placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActorPresence {
    /// Actor identifier.
    pub actor: Id,
    /// Location dictated by the actor's active world schedule at the current clock, if any.
    pub scheduled: Option<Id>,
    /// Explicit placement stored in the actor's `location_var` (`None` if unset or untracked).
    pub placed: Option<Id>,
    /// Effective resolved location under the engine's [`crate::PresencePolicy`].
    pub effective: Option<Id>,
}

/// Reason an achievement's reward grant was deferred under
/// [`crate::AchievementRewardPolicy::DeferOnRewardFailure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeferredRewardReason {
    /// Adding reward items would exceed `max_stack`.
    InventoryFull {
        /// Item whose stack cap would be exceeded.
        item: Id,
    },
    /// Crediting reward currency would exceed `max_balance`.
    CurrencyCapExceeded {
        /// Currency whose balance cap would be exceeded.
        currency: Id,
    },
}

/// Bridge-friendly, plain-data command accepted by [`crate::Engine::step`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineCommand {
    /// Start the story or advance past a resting `Say`, `Screen`, or completed `MinigameRequest` frame.
    Continue,
    /// Select a 0-based visible option at a resting `Menu` frame.
    Choose(usize),
    /// Travel to an adjacent unlocked location via `vn-world`.
    Travel {
        /// Destination location ID.
        to: Id,
    },
    /// Purchase `qty` units of `item` from `shop` via `vn-sim`.
    Buy {
        /// Shop identifier.
        shop: Id,
        /// Item identifier.
        item: Id,
        /// Quantity to purchase (`>= 1`).
        qty: u32,
    },
    /// Sell `qty` units of `item` to `shop` via `vn-sim`.
    Sell {
        /// Shop identifier.
        shop: Id,
        /// Item identifier.
        item: Id,
        /// Quantity to sell (`>= 1`).
        qty: u32,
    },
    /// Execute an atomic multi-line buy/sell cart (supporting trade-ins) at `shop`.
    Transact {
        /// Shop identifier.
        shop: Id,
        /// Ordered trade lines.
        lines: Vec<TradeLine>,
    },
    /// Apply an atomic currency/item grant bundle via `vn-sim`.
    Grant {
        /// Grants to apply atomically.
        grants: Vec<Grant>,
    },
    /// Roll a deterministic loot table via `vn-sim`.
    RollLoot {
        /// Loot table identifier.
        table: Id,
    },
    /// Restock all limited entries in `shop` to their defaults via `vn-sim`.
    Restock {
        /// Shop identifier.
        shop: Id,
    },
    /// Advance a quest along a declared transition edge via `vn-world`.
    AdvanceQuest {
        /// Quest identifier.
        quest: Id,
        /// Target successor stage identifier.
        to_stage: Id,
    },
    /// Change an actor's worn outfit via `vn-actor`.
    SetOutfit {
        /// Actor identifier.
        actor: Id,
        /// Outfit identifier.
        outfit: Id,
    },
    /// Change an actor's pose via `vn-actor`.
    SetPose {
        /// Actor identifier.
        actor: Id,
        /// Pose identifier.
        pose: Id,
    },
    /// Open a management/overlay screen over the story (suspending story inputs).
    OpenScreen {
        /// Screen identifier.
        screen: Id,
    },
    /// Close the currently open management/overlay screen and return to [`Mode::Story`].
    CloseScreen,
    /// Enter a registered headless minigame session with plain-data parameters.
    StartMinigame {
        /// Registered minigame identifier.
        id: Id,
        /// Plain-data entry parameters.
        params: BTreeMap<Id, Value>,
    },
    /// Forward a generic input event to the active minigame session.
    MinigameInput(MinigameInput),
    /// Advance the active minigame session by a deterministic logical delta time in milliseconds.
    Tick {
        /// Logical elapsed milliseconds (never wall clock).
        dt_ms: u32,
    },
    /// Persist the current run (`GameState` + `StorySnapshot`) and `PersistentProfile` to `slot`.
    Save {
        /// Target save slot index (conventionally [`crate::AUTOSAVE_SLOT`] `0` for autosave).
        slot: u32,
    },
    /// Load and validate a saved run from `slot`, replacing active run state on success.
    Load {
        /// Source save slot index.
        slot: u32,
    },
    /// Undo to the previous paired rollback checkpoint (or abort an active minigame to pre-entry).
    Undo,
    /// Redo a previously undone paired rollback checkpoint.
    Redo,
    /// Reset run state and story machine to a fresh game with `seed`, preserving `PersistentProfile`.
    NewGame {
        /// Deterministic RNG seed for the new run.
        seed: u64,
    },
}

impl EngineCommand {
    /// Static human-readable command name used in structured mode-violation errors.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Continue => "Continue",
            Self::Choose(_) => "Choose",
            Self::Travel { .. } => "Travel",
            Self::Buy { .. } => "Buy",
            Self::Sell { .. } => "Sell",
            Self::Transact { .. } => "Transact",
            Self::Grant { .. } => "Grant",
            Self::RollLoot { .. } => "RollLoot",
            Self::Restock { .. } => "Restock",
            Self::AdvanceQuest { .. } => "AdvanceQuest",
            Self::SetOutfit { .. } => "SetOutfit",
            Self::SetPose { .. } => "SetPose",
            Self::OpenScreen { .. } => "OpenScreen",
            Self::CloseScreen => "CloseScreen",
            Self::StartMinigame { .. } => "StartMinigame",
            Self::MinigameInput(_) => "MinigameInput",
            Self::Tick { .. } => "Tick",
            Self::Save { .. } => "Save",
            Self::Load { .. } => "Load",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::NewGame { .. } => "NewGame",
        }
    }
}

/// Plain-data fact emitted in execution order as part of [`EngineOutput`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    /// A registered host command completed execution.
    HostCommandExecuted {
        /// Dispatched host effect identifier.
        effect: Id,
    },
    /// A world trigger evaluated to `true` and emitted its command.
    TriggerFired {
        /// Trigger identifier.
        trigger: Id,
        /// Command identifier dispatched for this trigger.
        command: Id,
    },
    /// An achievement was newly unlocked in [`vn_state::PersistentProfile`].
    AchievementUnlocked {
        /// Unlocked achievement identifier.
        achievement: Id,
        /// Localization key for the achievement title.
        title_key: Id,
        /// Reward grant receipt, if the achievement had non-empty rewards.
        reward: Option<GrantOutcome>,
    },
    /// An achievement's condition was met, but its reward could not fit and was deferred.
    AchievementRewardDeferred {
        /// Deferred achievement identifier.
        achievement: Id,
        /// Capacity reason preventing immediate reward grant.
        reason: DeferredRewardReason,
    },
    /// A quest transitioned to a new stage.
    QuestAdvanced {
        /// Quest identifier.
        quest: Id,
        /// Stage before the transition.
        previous: Id,
        /// Stage after the transition.
        current: Id,
    },
    /// A world clue was discovered (idempotent; `newly_discovered` is `false` if already known).
    ClueDiscovered {
        /// Clue identifier.
        clue: Id,
        /// `true` if this call added the clue for the first time.
        newly_discovered: bool,
    },
    /// The player traveled to a new location.
    TravelArrived(TravelOutcome),
    /// A shop purchase, sale, or multi-line transaction completed.
    TransactionCompleted(TransactionOutcome),
    /// An atomic currency/item grant bundle was applied.
    GrantApplied(GrantOutcome),
    /// A recipe was crafted atomically via `vn-sim`.
    CraftCompleted(CraftOutcome),
    /// A loot table was rolled and its award granted.
    LootRolled(LootOutcome),
    /// A shop's limited stock entries were restocked.
    ShopRestocked(RestockOutcome),
    /// A currency balance was modified directly (e.g. via host command).
    CurrencyChanged(BalanceOutcome),
    /// An item count was modified directly (e.g. via host command).
    ItemCountChanged(CountOutcome),
    /// An actor stat was set or modified.
    ActorStatChanged {
        /// Actor identifier.
        actor: Id,
        /// Stat identifier.
        stat: Id,
        /// Stat change details (including whether clamping occurred).
        change: vn_actor::StatChange,
    },
    /// An actor's worn outfit changed.
    ActorOutfitChanged {
        /// Actor identifier.
        actor: Id,
        /// Outfit before change.
        previous: Id,
        /// Outfit after change.
        current: Id,
    },
    /// An actor's pose changed.
    ActorPoseChanged {
        /// Actor identifier.
        actor: Id,
        /// Pose before change.
        previous: Id,
        /// Pose after change.
        current: Id,
    },
    /// An actor's explicit placement changed.
    ActorLocationChanged {
        /// Actor identifier.
        actor: Id,
        /// Placement before change.
        previous: Option<Id>,
        /// Placement after change.
        current: Option<Id>,
    },
    /// The logical clock was advanced directly (e.g. via host command).
    ClockAdvanced {
        /// Total elapsed minutes before advance.
        previous_minute: u64,
        /// Total elapsed minutes after advance.
        current_minute: u64,
    },
    /// A management/overlay screen was opened.
    ScreenOpened {
        /// Opened screen identifier.
        screen: Id,
    },
    /// A management/overlay screen was closed.
    ScreenClosed {
        /// Closed screen identifier.
        screen: Id,
    },
    /// A headless minigame session started.
    MinigameStarted {
        /// Started minigame identifier.
        minigame: Id,
    },
    /// A headless minigame session finished and its outcome was applied.
    MinigameFinished {
        /// Finished minigame identifier.
        minigame: Id,
        /// Outcome returned by the minigame.
        outcome: MinigameOutcome,
    },
    /// An active minigame session was aborted (e.g. via Undo) and pre-entry state restored.
    MinigameAborted {
        /// Aborted minigame identifier.
        minigame: Id,
    },
    /// Current run and persistent profile were saved to disk.
    GameSaved {
        /// Target save slot.
        slot: u32,
        /// Monotonic generation written for the run slot.
        generation: u64,
        /// Monotonic generation written for the persistent profile.
        profile_generation: u64,
    },
    /// A saved run was validated and loaded from disk.
    GameLoaded {
        /// Source save slot.
        slot: u32,
        /// Generation of the loaded run save.
        generation: u64,
        /// Whether primary or backup file won.
        source: LoadSource,
        /// `true` if primary was missing, corrupt, or older than backup.
        fell_back: bool,
    },
    /// A save created against an earlier version of the same story program was loaded
    /// under [`crate::LoadPolicy::PatchCompatible`].
    ProgramPatched {
        /// Program identifier.
        program: Id,
        /// Content hash recorded in the loaded save file.
        saved_hash: u64,
        /// Content hash of the currently loaded story program.
        current_hash: u64,
    },
    /// Paired rollback restored the previous checkpoint.
    Undone {
        /// Remaining undo checkpoints available.
        undo_remaining: usize,
        /// Redo checkpoints now available.
        redo_available: usize,
    },
    /// Paired rollback re-applied a previously undone checkpoint.
    Redone {
        /// Remaining undo checkpoints available.
        undo_remaining: usize,
        /// Redo checkpoints still available.
        redo_available: usize,
    },
    /// A fresh run was initialized with `seed` (preserving persistent profile).
    NewGameStarted {
        /// Seed used to initialize the fresh run RNG.
        seed: u64,
    },
}

/// Complete plain-data output returned by every successful [`crate::Engine::step`].
///
/// Native shells and UI layers render exclusively from this output without holding
/// references into [`crate::Engine`] internals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineOutput {
    /// Current resting story frame (if any).
    pub frame: Option<Frame>,
    /// Current minigame frame (set when stepping a minigame).
    pub minigame_frame: Option<MinigameFrame>,
    /// Presentation-agnostic cues collected in order during this step.
    pub cues: Vec<Cue>,
    /// Blocking story node IDs rested on during this step.
    pub visited: Vec<Id>,
    /// Ordered facts that occurred during this step.
    pub events: Vec<EngineEvent>,
    /// Active engine mode after the step completed.
    pub mode: Mode,
    /// Deterministic 64-bit hash of [`vn_state::GameState`] after the step completed.
    pub state_hash: u64,
}
