//! Core [`Engine`] orchestrator: startup validation, atomic fixed-order stepping,
//! presence join, achievements, minigames, paired rollback, and save/load coordination.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use vn_actor::ActorCatalog;
use vn_core::{Id, Interner, Value};
use vn_save::{LoadOutcome, SaveStore};
use vn_sim::{Grant, SimCatalog, SimError};
use vn_state::{GameState, PersistentProfile, StageState};
use vn_story::{Cue, Frame, FrameKind, HostCommand, Input, Program, StoryMachine, StorySnapshot};
use vn_world::WorldCatalog;

use crate::bundle::ContentBundle;
use crate::config::{
    AchievementRewardPolicy, CheckpointPolicy, EngineConfig, LoadPolicy, PresencePolicy,
    MAX_ACHIEVEMENTS, VOICE_CHANNEL_NAME,
};
use crate::error::{
    ConditionOwner, MinigameBudgetKind, RuntimeError, StartupIssue, StepPhase, VarCatalogOwner,
};
use crate::host::{std_builtin, HostContext, HostRegistry};
use crate::minigame::{
    fork_rng, MinigameFrame, MinigameInput, MinigameOutcome, MinigameRegistry, MinigameSession,
    MinigameSpec, MinigameStatus,
};
use crate::rollback::PairedRollback;
use crate::types::{
    AchievementDef, ActorPresence, BacklogEntry, DeferredRewardReason, EngineCommand, EngineEvent,
    EngineOutput, Mode,
};

/// Saved pre-entry state held while a minigame session is active so abort, budget-exceeded,
/// or post-completion rollback can restore the exact pre-entry boundary.
struct StoryStepResult {
    frame: Frame,
    cues: Vec<Cue>,
    visited: Vec<Id>,
    events: Vec<EngineEvent>,
    started_minigame: Option<(Id, Box<dyn MinigameSession>, MinigameSpec)>,
}

struct ValidatedStartup {
    achievements: Vec<AchievementDef>,
    owned_vars: BTreeSet<Id>,
    known_vars: BTreeSet<Id>,
}

struct ActiveMinigame {
    id: Id,
    session: Box<dyn MinigameSession>,
    spec: MinigameSpec,
    steps_taken: u64,
    elapsed_ms: u64,
    pre_entry_state: GameState,
    pre_entry_story: StorySnapshot,
    pre_entry_frame: Option<Frame>,
    pre_entry_rendered_menu: Option<(Id, Vec<usize>)>,
    pre_entry_profile: PersistentProfile,
    pre_entry_mode: Mode,
    pre_entry_backlog: VecDeque<BacklogEntry>,
}

/// Deterministic headless orchestrator owning one running game instance.
///
/// # Threading & FFI Contract
/// `Engine` is `Send` (all owned catalogs, state, registries, and sessions are `Send`)
/// and `!Sync` (all stepping takes `&mut self`). Native shells (Android JNI, Windows FFI)
/// must own the `Engine` on a single dedicated thread (or guard it externally) and wrap
/// FFI calls with `std::panic::catch_unwind`. `Engine` itself never panics on hostile
/// content, state, or commands.
///
/// # Panic Containment
/// Host command handlers and minigame factories/sessions are invoked inside
/// `std::panic::catch_unwind` so a panicking extension cannot leave engine mode,
/// state, or an active minigame session inconsistent. On panic, pre-step state is
/// restored and a typed [`RuntimeError::HostHandlerPanicked`] or
/// [`RuntimeError::MinigamePanicked`] error is returned. Note that builds compiled
/// with `panic = "abort"` cannot be protected by `catch_unwind`.
pub struct Engine {
    actors: ActorCatalog,
    world: WorldCatalog,
    sim: SimCatalog,
    achievements: Vec<AchievementDef>,
    owned_vars: BTreeSet<Id>,
    known_vars: BTreeSet<Id>,
    host_registry: HostRegistry,
    minigame_registry: MinigameRegistry,
    interner: Interner,
    config: EngineConfig,
    state: GameState,
    profile: PersistentProfile,
    story: StoryMachine,
    current_frame: Option<Frame>,
    backlog: VecDeque<BacklogEntry>,
    rollback: PairedRollback,
    mode: Mode,
    active_minigame: Option<ActiveMinigame>,
    save_store: Option<SaveStore>,
    run_generations: BTreeMap<u32, u64>,
    profile_generation: u64,
    profile_loaded: bool,
    voice_channel: Id,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("mode", &self.mode)
            .field("state_hash", &self.state.state_hash())
            .field("undo_len", &self.rollback.undo_len())
            .field("redo_len", &self.rollback.redo_len())
            .field("has_save_store", &self.save_store.is_some())
            .finish()
    }
}

impl Engine {
    /// Validates `bundle` and `config`, initializes fresh catalog state with `seed`,
    /// and returns a ready [`Engine`] in [`Mode::Story`].
    pub fn new(
        bundle: ContentBundle,
        config: EngineConfig,
        seed: u64,
    ) -> Result<Self, RuntimeError> {
        Self::construct(bundle, config, seed, None)
    }

    /// Validates `bundle` and `config`, attaches `save_store`, initializes fresh
    /// catalog state with `seed`, and returns a ready [`Engine`] in [`Mode::Story`].
    pub fn with_save_store(
        bundle: ContentBundle,
        config: EngineConfig,
        seed: u64,
        save_store: SaveStore,
    ) -> Result<Self, RuntimeError> {
        Self::construct(bundle, config, seed, Some(save_store))
    }

    fn construct(
        mut bundle: ContentBundle,
        config: EngineConfig,
        seed: u64,
        save_store: Option<SaveStore>,
    ) -> Result<Self, RuntimeError> {
        if let Err(crate::error::RegistryError::LimitExceeded { kind, limit }) =
            std_builtin::auto_register_interned(&mut bundle.host_registry, &bundle.interner)
        {
            return Err(RuntimeError::StartupValidation {
                issues: vec![StartupIssue::LimitExceeded {
                    kind,
                    limit,
                    actual: limit.saturating_add(1),
                }],
            });
        }

        let ValidatedStartup {
            achievements,
            owned_vars,
            known_vars,
        } = validate_startup(&bundle, &config)?;

        let rollback =
            PairedRollback::with_capacity(config.rollback_capacity).map_err(|source| {
                RuntimeError::Core {
                    phase: StepPhase::Startup,
                    context: "rollback_capacity",
                    source,
                }
            })?;

        let (state, story) = init_fresh_run(
            &bundle.program,
            &bundle.actors,
            &bundle.world,
            &bundle.sim,
            &config,
            seed,
            StepPhase::Startup,
        )?;

        let voice_channel = bundle.interner.intern(VOICE_CHANNEL_NAME);
        let backlog_capacity = config.backlog_capacity;
        Ok(Self {
            actors: bundle.actors,
            world: bundle.world,
            sim: bundle.sim,
            achievements,
            owned_vars,
            known_vars,
            host_registry: bundle.host_registry,
            minigame_registry: bundle.minigame_registry,
            interner: bundle.interner,
            config,
            state,
            profile: PersistentProfile::new(),
            story,
            current_frame: None,
            backlog: VecDeque::with_capacity(backlog_capacity),
            rollback,
            mode: Mode::Story,
            active_minigame: None,
            save_store,
            run_generations: BTreeMap::new(),
            profile_generation: 0,
            profile_loaded: false,
            voice_channel,
        })
    }

    /// Attaches or replaces the [`SaveStore`] used by `Save`/`Load` and profile persistence.
    ///
    /// Resets the profile-loaded guard so persisting over an existing on-disk profile
    /// requires calling [`Engine::load_profile`] on the newly attached store first.
    pub fn attach_save_store(&mut self, store: SaveStore) {
        self.save_store = Some(store);
        self.profile_loaded = false;
    }

    /// Read-only access to the live [`GameState`].
    #[must_use]
    pub const fn state(&self) -> &GameState {
        &self.state
    }

    /// Read-only access to the cross-run [`PersistentProfile`].
    #[must_use]
    pub const fn profile(&self) -> &PersistentProfile {
        &self.profile
    }

    /// Read-only access to the bundle [`Interner`].
    #[must_use]
    pub const fn interner(&self) -> &Interner {
        &self.interner
    }

    /// Active [`Mode`] of the engine.
    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// Active [`EngineConfig`].
    #[must_use]
    pub const fn config(&self) -> &EngineConfig {
        &self.config
    }

    /// Interned channel [`Id`] used when emitting voice audio cues (`"voice"`).
    #[must_use]
    pub const fn voice_channel(&self) -> Id {
        self.voice_channel
    }

    /// Read-only access to [`ActorCatalog`].
    #[must_use]
    pub const fn actors(&self) -> &ActorCatalog {
        &self.actors
    }

    /// Read-only access to [`WorldCatalog`].
    #[must_use]
    pub const fn world(&self) -> &WorldCatalog {
        &self.world
    }

    /// Read-only access to [`SimCatalog`].
    #[must_use]
    pub const fn sim(&self) -> &SimCatalog {
        &self.sim
    }

    /// Read-only access to the loaded story [`Program`].
    #[must_use]
    pub const fn program(&self) -> &Program {
        self.story.program()
    }

    /// Current resting story [`Frame`], if any.
    #[must_use]
    pub const fn current_frame(&self) -> Option<&Frame> {
        self.current_frame.as_ref()
    }

    /// Read-only access to the tracked presentation [`StageState`] (background, actors, audio).
    #[must_use]
    pub const fn stage(&self) -> &StageState {
        self.state.stage()
    }

    /// Read-only access to the dialogue backlog ring buffer (oldest to newest).
    #[must_use]
    pub const fn backlog(&self) -> &VecDeque<BacklogEntry> {
        &self.backlog
    }

    /// Number of entries currently stored in the dialogue backlog ring buffer.
    #[must_use]
    pub fn backlog_len(&self) -> usize {
        self.backlog.len()
    }

    /// Deterministic 64-bit hash of the live [`GameState`].
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        self.state.state_hash()
    }

    /// Returns `true` if `Undo` can currently restore a prior checkpoint (or abort a minigame).
    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.active_minigame.is_some() || self.rollback.can_undo()
    }

    /// Returns `true` if `Redo` can currently re-apply an undone checkpoint.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.active_minigame.is_none() && self.rollback.can_redo()
    }

    /// Number of paired undo checkpoints currently buffered.
    #[must_use]
    pub fn undo_len(&self) -> usize {
        self.rollback.undo_len()
    }

    /// Number of paired redo checkpoints currently buffered.
    #[must_use]
    pub fn redo_len(&self) -> usize {
        self.rollback.redo_len()
    }

    // -----------------------------------------------------------------------
    // Pure presence queries (world schedules × actor placement)
    // -----------------------------------------------------------------------

    /// Computes an actor's scheduled, explicitly placed, and effective location under
    /// [`EngineConfig::presence_policy`]. Pure query — performs no mutation.
    pub fn effective_location(&self, actor: Id) -> Result<ActorPresence, RuntimeError> {
        let Some(actor_def) = self.actors.actor(actor) else {
            return Err(RuntimeError::Actor {
                phase: StepPhase::Query,
                effect: None,
                source: if actor.is_valid() {
                    vn_actor::ActorError::UnknownActor { actor }
                } else {
                    vn_actor::ActorError::InvalidId { field: "actor" }
                },
            });
        };

        let scheduled = self.world.scheduled_location(actor, self.state.clock());
        let (has_location_var, placed) = if actor_def.location_var.is_some() {
            let loc = self
                .actors
                .get_location(&self.state, actor)
                .map_err(|source| RuntimeError::Actor {
                    phase: StepPhase::Query,
                    effect: None,
                    source,
                })?;
            (true, loc)
        } else {
            (false, None)
        };

        let effective = match self.config.presence_policy {
            PresencePolicy::PlacementWinsWhenSet => placed.or(scheduled),
            PresencePolicy::PlacementWins => {
                if has_location_var {
                    placed
                } else {
                    scheduled
                }
            }
            PresencePolicy::ScheduleWins => scheduled.or(placed),
        };

        Ok(ActorPresence {
            actor,
            scheduled,
            placed,
            effective,
        })
    }

    /// Returns all actors whose effective location equals `location` under
    /// [`EngineConfig::presence_policy`], in ascending actor ID order. Pure query.
    pub fn actors_present(&self, location: Id) -> Result<Vec<ActorPresence>, RuntimeError> {
        if !location.is_valid() {
            return Err(RuntimeError::World {
                phase: StepPhase::Query,
                effect: None,
                source: vn_world::WorldError::InvalidId { field: "location" },
            });
        }
        if self.world.location(location).is_none() {
            return Err(RuntimeError::World {
                phase: StepPhase::Query,
                effect: None,
                source: vn_world::WorldError::UnknownLocation { location },
            });
        }

        let mut present = Vec::new();
        for actor_def in self.actors.actors() {
            let presence = self.effective_location(actor_def.id)?;
            if presence.effective == Some(location) {
                present.push(presence);
            }
        }
        Ok(present)
    }

    // -----------------------------------------------------------------------
    // Standalone profile persistence
    // -----------------------------------------------------------------------

    /// Persists [`PersistentProfile`] to the attached [`SaveStore`] with a strictly
    /// monotonic generation counter, returning the written generation.
    ///
    /// Refuses with [`RuntimeError::ProfileNotLoaded`] if a profile already exists on
    /// disk and this engine instance has never called [`Engine::load_profile`].
    pub fn save_profile(&mut self) -> Result<u64, RuntimeError> {
        let Some(store) = self.save_store.as_ref() else {
            return Err(RuntimeError::SaveStoreNotConfigured);
        };
        if !self.profile_loaded && store.has_profile() {
            return Err(RuntimeError::ProfileNotLoaded);
        }
        let gen = next_monotonic_gen(
            store
                .next_profile_generation()
                .map_err(|source| RuntimeError::Save {
                    phase: StepPhase::Save,
                    source,
                })?,
            self.profile_generation,
            vn_save::SlotTarget::Profile,
        )?;
        store
            .save_profile(gen, &self.profile, &self.interner)
            .map_err(|source| RuntimeError::Save {
                phase: StepPhase::Save,
                source,
            })?;
        self.profile_generation = gen;
        self.profile_loaded = true;
        Ok(gen)
    }

    /// Loads and validates [`PersistentProfile`] from the attached [`SaveStore`].
    ///
    /// Rejects saves introducing variable names absent from the engine [`Interner`];
    /// on any error the live profile and interner remain untouched.
    pub fn load_profile(&mut self) -> Result<LoadOutcome<()>, RuntimeError> {
        let Some(store) = self.save_store.as_ref() else {
            return Err(RuntimeError::SaveStoreNotConfigured);
        };
        let mut trial_interner = self.interner.clone();
        let outcome =
            store
                .load_profile(&mut trial_interner)
                .map_err(|source| RuntimeError::Save {
                    phase: StepPhase::Load,
                    source,
                })?;

        check_no_foreign_interned_names(&self.interner, &trial_interner)?;

        self.profile = outcome.data;
        self.profile_generation = self.profile_generation.max(outcome.generation);
        self.profile_loaded = true;
        Ok(LoadOutcome {
            data: (),
            source: outcome.source,
            generation: outcome.generation,
            fell_back: outcome.fell_back,
            source_version: outcome.source_version,
        })
    }

    // -----------------------------------------------------------------------
    // Editor / debugger hooks & rollback barrier (GAP-1)
    // -----------------------------------------------------------------------

    /// Clears both undo and redo rollback stacks, preventing subsequent `Undo`
    /// commands from crossing committed RNG, shop, or loot boundaries (`GAP-1`).
    pub fn rollback_barrier(&mut self) {
        self.rollback.clear();
    }

    /// Directly overrides a variable in [`GameState`] for editor/debugger testing.
    ///
    /// Clears pending redo history so rollback stays consistent with the override.
    pub fn set_var_override(&mut self, var: Id, value: Value) -> Result<(), RuntimeError> {
        self.state
            .set(var, value)
            .map_err(|source| RuntimeError::InvalidArgument {
                phase: StepPhase::Management,
                effect: None,
                reason: source.to_string(),
            })?;
        self.rollback.clear_redo();
        Ok(())
    }

    /// Removes a variable override from [`GameState`] if present, returning its previous value.
    pub fn clear_var_override(&mut self, var: Id) -> Option<Value> {
        let removed = self.state.remove(var);
        if removed.is_some() {
            self.rollback.clear_redo();
        }
        removed
    }

    /// Jumps story execution directly to `node` inside the loaded [`Program`] (editor debug hook).
    ///
    /// Clears the subroutine call stack, active frame, and rollback history, then advances
    /// atomically from `node` until the next resting frame. Restores prior state on error.
    pub fn jump_to_node(&mut self, node: Id) -> Result<EngineOutput, RuntimeError> {
        if !self.story.program().contains(node) {
            return Err(RuntimeError::Story {
                phase: StepPhase::StoryAdvance,
                source: vn_story::StoryError::UnknownNode { node },
            });
        }
        let pre_state = self.state.clone();
        let pre_story = self.story.to_snapshot();
        let pre_profile = self.profile.clone();
        let pre_frame = self.current_frame.clone();
        let pre_rendered_menu = self.story.rendered_menu_snapshot();
        let pre_mode = self.mode;
        let pre_backlog = self.backlog.clone();

        let snap = StorySnapshot {
            program: self.story.program().id().raw(),
            program_hash: self.story.program().content_hash(),
            call_stack: Vec::new(),
            ended: false,
        };
        if let Err(source) = self
            .state
            .set_position(Some(self.story.program().id()), Some(node))
        {
            return Err(RuntimeError::InvalidArgument {
                phase: StepPhase::StoryAdvance,
                effect: None,
                reason: source.to_string(),
            });
        }
        if let Err(source) = self.story.restore_snapshot(&snap) {
            self.restore_pre_step(
                pre_state,
                &pre_story,
                pre_profile,
                pre_frame,
                pre_rendered_menu,
                pre_mode,
                pre_backlog,
            );
            return Err(RuntimeError::Story {
                phase: StepPhase::StoryAdvance,
                source,
            });
        }
        self.current_frame = None;
        self.mode = Mode::Story;
        self.active_minigame = None;

        if let Ok(Some(frame)) = self.story.reconstruct_frame(&self.state) {
            self.current_frame = Some(frame);
            self.rollback.clear();
            return Ok(self.build_output(Vec::new(), vec![node], Vec::new(), None));
        }

        match self.exec_story_step(Input::Continue) {
            Ok(output) => {
                self.rollback.clear();
                Ok(output)
            }
            Err(err) => {
                self.restore_pre_step(
                    pre_state,
                    &pre_story,
                    pre_profile,
                    pre_frame,
                    pre_rendered_menu,
                    pre_mode,
                    pre_backlog,
                );
                Err(err)
            }
        }
    }

    /// Hot-reloads `program` while preserving compatible [`GameState`] and call frames.
    ///
    /// Returns `Ok(true)` if the new program's [`Program::content_hash`] differed and was
    /// swapped in, or `Ok(false)` if unchanged. On incompatibility, leaves the running
    /// engine completely untouched and returns an error.
    pub fn hot_reload_program(&mut self, program: Program) -> Result<bool, RuntimeError> {
        let old_hash = self.story.program().content_hash();
        let new_hash = program.content_hash();
        if old_hash == new_hash {
            return Ok(false);
        }
        let snapshot = self.story.to_snapshot();
        let mut next_story = StoryMachine::from_snapshot_compatible_with_limits(
            program,
            &snapshot,
            self.config.story_step_limit,
            self.config.story_max_call_depth,
        )
        .map_err(|source| RuntimeError::Story {
            phase: StepPhase::Load,
            source,
        })?;
        let rebuilt_frame = next_story
            .reconstruct_frame(&self.state)
            .map_err(|source| RuntimeError::Story {
                phase: StepPhase::Load,
                source,
            })?;
        self.story = next_story;
        self.current_frame = rebuilt_frame;
        self.rollback.clear();
        Ok(true)
    }

    // -----------------------------------------------------------------------
    // Main atomic step entry point
    // -----------------------------------------------------------------------

    /// Executes one atomic engine command in the current [`Mode`].
    ///
    /// On any error during story advancement, management mutation, host dispatch,
    /// trigger evaluation, or achievement evaluation, `GameState`, `StoryMachine`,
    /// `PersistentProfile`, and `Mode` are restored bit-identically to their pre-step
    /// state and rollback history is untouched.
    pub fn step(&mut self, command: EngineCommand) -> Result<EngineOutput, RuntimeError> {
        self.check_mode_legality(&command)?;

        match command {
            EngineCommand::OpenScreen { screen } => self.exec_open_screen(screen),
            EngineCommand::CloseScreen => self.exec_close_screen(),
            EngineCommand::StartMinigame { id, params } => self.exec_start_minigame(id, &params),
            EngineCommand::MinigameInput(input) => self.exec_minigame_input(input),
            EngineCommand::Tick { dt_ms } => {
                self.exec_minigame_input(MinigameInput::Tick { elapsed_ms: dt_ms })
            }
            EngineCommand::Save { slot } => self.exec_save(slot),
            EngineCommand::Load { slot } => self.exec_load(slot),
            EngineCommand::Undo => self.exec_undo(),
            EngineCommand::Redo => self.exec_redo(),
            EngineCommand::NewGame { seed } => self.exec_new_game(seed),
            EngineCommand::Continue => self.exec_story_step(Input::Continue),
            EngineCommand::Choose(index) => self.exec_story_step(Input::Choose(index)),
            other => self.exec_management_step(other),
        }
    }

    fn check_mode_legality(&self, command: &EngineCommand) -> Result<(), RuntimeError> {
        let legal = match self.mode {
            Mode::Story => !matches!(
                command,
                EngineCommand::CloseScreen
                    | EngineCommand::MinigameInput(_)
                    | EngineCommand::Tick { .. }
            ),
            Mode::Screen(_) => !matches!(
                command,
                EngineCommand::Continue
                    | EngineCommand::Choose(_)
                    | EngineCommand::MinigameInput(_)
                    | EngineCommand::Tick { .. }
            ),
            Mode::Minigame(_) => matches!(
                command,
                EngineCommand::MinigameInput(_)
                    | EngineCommand::Tick { .. }
                    | EngineCommand::Undo
                    | EngineCommand::Load { .. }
                    | EngineCommand::NewGame { .. }
            ),
        };
        if !legal {
            return Err(RuntimeError::IllegalInMode {
                command: command.name(),
                mode: self.mode,
            });
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Mode switches (non-mutating)
    // -----------------------------------------------------------------------

    fn exec_open_screen(&mut self, screen: Id) -> Result<EngineOutput, RuntimeError> {
        if !screen.is_valid() {
            return Err(RuntimeError::InvalidArgument {
                phase: StepPhase::ModeCheck,
                effect: None,
                reason: "screen ID must be non-zero".to_string(),
            });
        }
        self.mode = Mode::Screen(screen);
        Ok(self.build_output(
            Vec::new(),
            Vec::new(),
            vec![EngineEvent::ScreenOpened { screen }],
            None,
        ))
    }

    fn exec_close_screen(&mut self) -> Result<EngineOutput, RuntimeError> {
        let Mode::Screen(screen) = self.mode else {
            return Err(RuntimeError::IllegalInMode {
                command: "CloseScreen",
                mode: self.mode,
            });
        };
        self.mode = Mode::Story;
        Ok(self.build_output(
            Vec::new(),
            Vec::new(),
            vec![EngineEvent::ScreenClosed { screen }],
            None,
        ))
    }

    // -----------------------------------------------------------------------
    // Story & management atomic pipeline
    // -----------------------------------------------------------------------

    fn exec_story_step(&mut self, input: Input) -> Result<EngineOutput, RuntimeError> {
        let pre_state = self.state.clone();
        let pre_story = self.story.to_snapshot();
        let pre_profile = self.profile.clone();
        let pre_frame = self.current_frame.clone();
        let pre_rendered_menu = self.story.rendered_menu_snapshot();
        let pre_backlog = self.backlog.clone();
        let pre_mode = self.mode;

        let result = (|| -> Result<StoryStepResult, RuntimeError> {
            let outcome = self
                .story
                .advance(&mut self.state, &mut self.profile, input)
                .map_err(|source| RuntimeError::Story {
                    phase: StepPhase::StoryAdvance,
                    source,
                })?;

            let mut events = Vec::new();
            let mut dispatched = 0usize;

            self.dispatch_host_commands(
                &outcome.host_commands,
                StepPhase::HostDispatch,
                &mut dispatched,
                &mut events,
            )?;
            self.run_triggers_and_achievements(&mut dispatched, &mut events)?;

            let started_minigame = if outcome.frame.kind == FrameKind::MinigameRequest {
                let id = outcome
                    .frame
                    .minigame
                    .ok_or_else(|| RuntimeError::InvalidArgument {
                        phase: StepPhase::MinigameStart,
                        effect: None,
                        reason: "MinigameRequest frame missing minigame ID".to_string(),
                    })?;
                if !id.is_valid() || !self.minigame_registry.contains(id) {
                    return Err(RuntimeError::UnknownMinigame { id });
                }
                let child_rng = fork_rng(self.state.rng_mut(), id);
                let params = &outcome.frame.minigame_params;
                let create_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    self.minigame_registry.create(id, params, child_rng)
                }));
                let (session, spec) = match create_result {
                    Ok(Ok(pair)) => pair,
                    Ok(Err(Some(source))) => {
                        return Err(RuntimeError::MinigameFailed {
                            minigame: id,
                            phase: StepPhase::MinigameStart,
                            source,
                        });
                    }
                    Ok(Err(None)) => {
                        return Err(RuntimeError::UnknownMinigame { id });
                    }
                    Err(payload) => {
                        return Err(RuntimeError::MinigamePanicked {
                            minigame: id,
                            phase: StepPhase::MinigameStart,
                            message: extract_panic_message(payload),
                        });
                    }
                };
                events.push(EngineEvent::MinigameStarted { minigame: id });
                Some((id, session, spec))
            } else {
                None
            };

            let prev_had_voice = pre_frame
                .as_ref()
                .is_some_and(|f| f.kind == FrameKind::Say && f.voice.is_some());
            let mut cues = Vec::with_capacity(outcome.cues.len() + 2);
            if matches!(input, Input::Continue)
                && prev_had_voice
                && self.config.stop_voice_on_continue
            {
                cues.push(Cue::StopAudio {
                    channel: self.voice_channel,
                });
            }
            cues.extend(outcome.cues);
            if outcome.frame.kind == FrameKind::Say {
                if let Some(voice_cue) = outcome.frame.voice {
                    let already_emitted = cues
                        .iter()
                        .rev()
                        .take_while(|c| {
                            !matches!(c, Cue::StopAudio { channel } if *channel == self.voice_channel)
                        })
                        .any(|c| {
                            *c == Cue::Audio {
                                channel: self.voice_channel,
                                cue: voice_cue,
                            }
                        });
                    if !already_emitted {
                        cues.push(Cue::Audio {
                            channel: self.voice_channel,
                            cue: voice_cue,
                        });
                    }
                }
            }

            Ok(StoryStepResult {
                frame: outcome.frame,
                cues,
                visited: outcome.visited,
                events,
                started_minigame,
            })
        })();

        match result {
            Ok(StoryStepResult {
                frame,
                cues,
                visited,
                events,
                started_minigame,
            }) => {
                if let Some((id, session, spec)) = started_minigame {
                    self.active_minigame = Some(ActiveMinigame {
                        id,
                        session,
                        spec,
                        steps_taken: 0,
                        elapsed_ms: 0,
                        pre_entry_state: pre_state,
                        pre_entry_story: pre_story,
                        pre_entry_frame: pre_frame,
                        pre_entry_rendered_menu: pre_rendered_menu,
                        pre_entry_profile: pre_profile,
                        pre_entry_mode: pre_mode,
                        pre_entry_backlog: pre_backlog,
                    });
                    self.mode = Mode::Minigame(id);
                    self.current_frame = Some(frame);
                } else {
                    self.record_backlog_if_say(&frame);
                    self.current_frame = Some(frame);
                    self.rollback.commit_checkpoint(
                        &pre_state,
                        pre_story,
                        pre_frame,
                        pre_rendered_menu,
                        pre_backlog,
                    );
                }
                Ok(self.build_output(cues, visited, events, None))
            }
            Err(err) => {
                self.restore_pre_step(
                    pre_state,
                    &pre_story,
                    pre_profile,
                    pre_frame,
                    pre_rendered_menu,
                    pre_mode,
                    pre_backlog,
                );
                Err(err)
            }
        }
    }

    fn exec_management_step(
        &mut self,
        command: EngineCommand,
    ) -> Result<EngineOutput, RuntimeError> {
        let pre_state = self.state.clone();
        let pre_story = self.story.to_snapshot();
        let pre_profile = self.profile.clone();
        let pre_frame = self.current_frame.clone();
        let pre_rendered_menu = self.story.rendered_menu_snapshot();
        let pre_backlog = self.backlog.clone();
        let pre_mode = self.mode;

        let result = (|| -> Result<(Vec<EngineEvent>, Option<Option<Frame>>), RuntimeError> {
            let mut events = Vec::new();
            let mut dispatched = 0usize;

            match command {
                EngineCommand::Travel { to } => {
                    let outcome = self.world.travel(&mut self.state, to).map_err(|source| {
                        RuntimeError::World {
                            phase: StepPhase::Management,
                            effect: None,
                            source,
                        }
                    })?;
                    events.push(EngineEvent::TravelArrived(outcome));
                }
                EngineCommand::Buy { shop, item, qty } => {
                    let outcome =
                        self.sim
                            .buy(&mut self.state, shop, item, qty)
                            .map_err(|source| RuntimeError::Sim {
                                phase: StepPhase::Management,
                                effect: None,
                                achievement: None,
                                source,
                            })?;
                    events.push(EngineEvent::TransactionCompleted(outcome));
                }
                EngineCommand::Sell { shop, item, qty } => {
                    let outcome =
                        self.sim
                            .sell(&mut self.state, shop, item, qty)
                            .map_err(|source| RuntimeError::Sim {
                                phase: StepPhase::Management,
                                effect: None,
                                achievement: None,
                                source,
                            })?;
                    events.push(EngineEvent::TransactionCompleted(outcome));
                }
                EngineCommand::Transact { shop, lines } => {
                    let outcome =
                        self.sim
                            .transact(&mut self.state, shop, &lines)
                            .map_err(|source| RuntimeError::Sim {
                                phase: StepPhase::Management,
                                effect: None,
                                achievement: None,
                                source,
                            })?;
                    events.push(EngineEvent::TransactionCompleted(outcome));
                }
                EngineCommand::Grant { grants } => {
                    let outcome = self.sim.grant(&mut self.state, &grants).map_err(|source| {
                        RuntimeError::Sim {
                            phase: StepPhase::Management,
                            effect: None,
                            achievement: None,
                            source,
                        }
                    })?;
                    events.push(EngineEvent::GrantApplied(outcome));
                }
                EngineCommand::RollLoot { table } => {
                    let outcome = self
                        .sim
                        .roll_loot(&mut self.state, table)
                        .map_err(|source| RuntimeError::Sim {
                            phase: StepPhase::Management,
                            effect: None,
                            achievement: None,
                            source,
                        })?;
                    events.push(EngineEvent::LootRolled(outcome));
                }
                EngineCommand::Restock { shop } => {
                    let outcome = self.sim.restock(&mut self.state, shop).map_err(|source| {
                        RuntimeError::Sim {
                            phase: StepPhase::Management,
                            effect: None,
                            achievement: None,
                            source,
                        }
                    })?;
                    events.push(EngineEvent::ShopRestocked(outcome));
                }
                EngineCommand::AdvanceQuest { quest, to_stage } => {
                    let outcome = self
                        .world
                        .advance_quest(&mut self.state, quest, to_stage)
                        .map_err(|source| RuntimeError::World {
                            phase: StepPhase::Management,
                            effect: None,
                            source,
                        })?;
                    events.push(EngineEvent::QuestAdvanced {
                        quest,
                        previous: outcome.previous,
                        current: outcome.current,
                    });
                }
                EngineCommand::SetOutfit { actor, outfit } => {
                    let outcome = self
                        .actors
                        .set_outfit(&mut self.state, actor, outfit)
                        .map_err(|source| RuntimeError::Actor {
                            phase: StepPhase::Management,
                            effect: None,
                            source,
                        })?;
                    events.push(EngineEvent::ActorOutfitChanged {
                        actor,
                        previous: outcome.previous,
                        current: outcome.current,
                    });
                }
                EngineCommand::SetPose { actor, pose } => {
                    let outcome =
                        self.actors
                            .set_pose(&mut self.state, actor, pose)
                            .map_err(|source| RuntimeError::Actor {
                                phase: StepPhase::Management,
                                effect: None,
                                source,
                            })?;
                    events.push(EngineEvent::ActorPoseChanged {
                        actor,
                        previous: outcome.previous,
                        current: outcome.current,
                    });
                }
                _ => {
                    return Err(RuntimeError::InvalidArgument {
                        phase: StepPhase::Management,
                        effect: None,
                        reason: "unexpected non-management command".to_string(),
                    });
                }
            }

            self.run_triggers_and_achievements(&mut dispatched, &mut events)?;

            let refreshed_frame = if matches!(
                self.current_frame.as_ref().map(|f| f.kind),
                Some(FrameKind::Menu)
            ) {
                let rebuilt = self
                    .story
                    .reconstruct_frame(&self.state)
                    .map_err(|source| RuntimeError::Story {
                        phase: StepPhase::Management,
                        source,
                    })?;
                Some(rebuilt)
            } else {
                None
            };

            Ok((events, refreshed_frame))
        })();

        match result {
            Ok((events, refreshed_frame)) => {
                if let Some(frame) = refreshed_frame {
                    self.current_frame = frame;
                }
                if self.config.checkpoint_policy == CheckpointPolicy::AllMutatingSteps {
                    self.rollback.commit_checkpoint(
                        &pre_state,
                        pre_story,
                        pre_frame,
                        pre_rendered_menu,
                        pre_backlog,
                    );
                } else {
                    self.rollback.clear_redo();
                }
                Ok(self.build_output(Vec::new(), Vec::new(), events, None))
            }
            Err(err) => {
                self.restore_pre_step(
                    pre_state,
                    &pre_story,
                    pre_profile,
                    pre_frame,
                    pre_rendered_menu,
                    pre_mode,
                    pre_backlog,
                );
                Err(err)
            }
        }
    }

    fn dispatch_host_commands(
        &mut self,
        commands: &[HostCommand],
        phase: StepPhase,
        dispatched: &mut usize,
        events: &mut Vec<EngineEvent>,
    ) -> Result<(), RuntimeError> {
        for cmd in commands {
            let next_count = dispatched.saturating_add(1);
            if next_count > self.config.max_commands_per_step {
                return Err(RuntimeError::CommandCapExceeded {
                    phase,
                    limit: self.config.max_commands_per_step,
                    attempted: next_count,
                });
            }
            *dispatched = next_count;

            let dispatch_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut ctx = HostContext::new(
                    &self.interner,
                    &self.actors,
                    &self.world,
                    &self.sim,
                    &mut self.state,
                    &mut self.profile,
                    phase,
                );
                self.host_registry
                    .dispatch_named(&mut ctx, cmd.effect, &cmd.args)
            }));
            let mut emitted = match dispatch_result {
                Ok(res) => res?,
                Err(payload) => {
                    return Err(RuntimeError::HostHandlerPanicked {
                        phase,
                        effect: cmd.effect,
                        message: extract_panic_message(payload),
                    });
                }
            };
            events.push(EngineEvent::HostCommandExecuted { effect: cmd.effect });
            events.append(&mut emitted);
        }
        Ok(())
    }

    fn run_triggers_and_achievements(
        &mut self,
        dispatched: &mut usize,
        events: &mut Vec<EngineEvent>,
    ) -> Result<(), RuntimeError> {
        // Step 4: Single atomic world trigger pass (no cascade / no second pass).
        let fired = self
            .world
            .evaluate_triggers(&mut self.state)
            .map_err(|source| RuntimeError::World {
                phase: StepPhase::TriggerEval,
                effect: None,
                source,
            })?;

        for trig in fired {
            events.push(EngineEvent::TriggerFired {
                trigger: trig.trigger,
                command: trig.command,
            });
            let cmd = HostCommand {
                effect: trig.command,
                args: BTreeMap::new(),
            };
            self.dispatch_host_commands(
                std::slice::from_ref(&cmd),
                StepPhase::TriggerDispatch,
                dispatched,
                events,
            )?;
        }

        // Step 5: Achievements evaluated in fixed ascending-ID order.
        for ach in &self.achievements {
            if self.profile.has_achievement(ach.id) {
                continue;
            }
            let met =
                ach.condition
                    .eval_bool(&self.state)
                    .map_err(|source| RuntimeError::Core {
                        phase: StepPhase::AchievementEval,
                        context: "achievement_condition",
                        source,
                    })?;
            if !met {
                continue;
            }

            let reward_outcome = if ach.reward.is_empty() {
                None
            } else {
                match self.sim.grant(&mut self.state, &ach.reward) {
                    Ok(outcome) => Some(outcome),
                    Err(SimError::InventoryFull { item, .. })
                        if self.config.achievement_reward_policy
                            == AchievementRewardPolicy::DeferOnRewardFailure =>
                    {
                        events.push(EngineEvent::AchievementRewardDeferred {
                            achievement: ach.id,
                            reason: DeferredRewardReason::InventoryFull { item },
                        });
                        continue;
                    }
                    Err(SimError::CurrencyCapExceeded { currency, .. })
                        if self.config.achievement_reward_policy
                            == AchievementRewardPolicy::DeferOnRewardFailure =>
                    {
                        events.push(EngineEvent::AchievementRewardDeferred {
                            achievement: ach.id,
                            reason: DeferredRewardReason::CurrencyCapExceeded { currency },
                        });
                        continue;
                    }
                    Err(source) => {
                        return Err(RuntimeError::Sim {
                            phase: StepPhase::AchievementEval,
                            effect: None,
                            achievement: Some(ach.id),
                            source,
                        });
                    }
                }
            };

            self.profile
                .unlock_achievement(ach.id)
                .map_err(|source| RuntimeError::Core {
                    phase: StepPhase::AchievementEval,
                    context: "unlock_achievement",
                    source,
                })?;

            events.push(EngineEvent::AchievementUnlocked {
                achievement: ach.id,
                title_key: ach.title_key,
                reward: reward_outcome,
            });
        }

        Ok(())
    }

    fn record_backlog_if_say(&mut self, frame: &Frame) {
        if frame.kind != FrameKind::Say {
            return;
        }
        let (Some(node), Some(text)) = (frame.node, frame.text) else {
            return;
        };
        if self.backlog.len() == self.config.backlog_capacity {
            let _ = self.backlog.pop_front();
        }
        self.backlog.push_back(BacklogEntry {
            node,
            speaker: frame.speaker,
            face: frame.face,
            text,
            text_args: frame.text_args.clone(),
            voice: frame.voice,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn restore_pre_step(
        &mut self,
        pre_state: GameState,
        pre_story: &StorySnapshot,
        pre_profile: PersistentProfile,
        pre_frame: Option<Frame>,
        pre_rendered_menu: Option<(Id, Vec<usize>)>,
        pre_mode: Mode,
        pre_backlog: VecDeque<BacklogEntry>,
    ) {
        self.state = pre_state;
        let _ = self.story.restore_snapshot(pre_story);
        self.story.restore_rendered_menu(pre_rendered_menu);
        self.profile = pre_profile;
        self.current_frame = pre_frame;
        self.mode = pre_mode;
        self.backlog = pre_backlog;
        self.active_minigame = None;
    }

    // -----------------------------------------------------------------------
    // Minigame lifecycle
    // -----------------------------------------------------------------------

    fn exec_start_minigame(
        &mut self,
        id: Id,
        params: &BTreeMap<Id, Value>,
    ) -> Result<EngineOutput, RuntimeError> {
        if !id.is_valid() || !self.minigame_registry.contains(id) {
            return Err(RuntimeError::UnknownMinigame { id });
        }

        let pre_entry_state = self.state.clone();
        let pre_entry_story = self.story.to_snapshot();
        let pre_entry_frame = self.current_frame.clone();
        let pre_entry_rendered_menu = self.story.rendered_menu_snapshot();
        let pre_entry_profile = self.profile.clone();
        let pre_entry_mode = self.mode;
        let pre_entry_backlog = self.backlog.clone();

        let child_rng = fork_rng(self.state.rng_mut(), id);
        let create_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.minigame_registry.create(id, params, child_rng)
        }));
        let (session, spec) = match create_result {
            Ok(Ok(pair)) => pair,
            Ok(Err(Some(source))) => {
                self.state = pre_entry_state;
                return Err(RuntimeError::MinigameFailed {
                    minigame: id,
                    phase: StepPhase::MinigameStart,
                    source,
                });
            }
            Ok(Err(None)) => {
                self.state = pre_entry_state;
                return Err(RuntimeError::UnknownMinigame { id });
            }
            Err(payload) => {
                self.state = pre_entry_state;
                return Err(RuntimeError::MinigamePanicked {
                    minigame: id,
                    phase: StepPhase::MinigameStart,
                    message: extract_panic_message(payload),
                });
            }
        };

        self.active_minigame = Some(ActiveMinigame {
            id,
            session,
            spec,
            steps_taken: 0,
            elapsed_ms: 0,
            pre_entry_state,
            pre_entry_story,
            pre_entry_frame,
            pre_entry_rendered_menu,
            pre_entry_profile,
            pre_entry_mode,
            pre_entry_backlog,
        });
        self.mode = Mode::Minigame(id);

        Ok(self.build_output(
            Vec::new(),
            Vec::new(),
            vec![EngineEvent::MinigameStarted { minigame: id }],
            None,
        ))
    }

    fn exec_minigame_input(&mut self, input: MinigameInput) -> Result<EngineOutput, RuntimeError> {
        let Some(mut active) = self.active_minigame.take() else {
            return Err(RuntimeError::IllegalInMode {
                command: "MinigameInput",
                mode: self.mode,
            });
        };

        let effective_max_steps = active
            .spec
            .max_steps
            .map_or(self.config.minigame_max_steps, |s| {
                s.min(self.config.minigame_max_steps)
            });
        let effective_step_budget = active
            .spec
            .max_work_units_per_step
            .map_or(self.config.minigame_step_budget, |s| {
                s.min(self.config.minigame_step_budget)
            });
        let effective_max_duration = match (
            active.spec.max_duration_ms,
            self.config.minigame_max_duration_ms,
        ) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };

        let next_steps = active.steps_taken.saturating_add(1);
        if next_steps > effective_max_steps {
            let minigame = active.id;
            self.abort_minigame_to_pre_entry(active);
            return Err(RuntimeError::MinigameBudgetExceeded {
                minigame,
                kind: MinigameBudgetKind::TotalSessionSteps,
                limit: effective_max_steps,
                actual: next_steps,
            });
        }

        let next_elapsed_ms = match input {
            MinigameInput::Tick { elapsed_ms } => {
                let next = active.elapsed_ms.saturating_add(u64::from(elapsed_ms));
                if let Some(limit) = effective_max_duration {
                    if next > limit {
                        let minigame = active.id;
                        self.abort_minigame_to_pre_entry(active);
                        return Err(RuntimeError::MinigameBudgetExceeded {
                            minigame,
                            kind: MinigameBudgetKind::MaxDurationMs,
                            limit,
                            actual: next,
                        });
                    }
                }
                next
            }
            _ => active.elapsed_ms,
        };

        let step_result = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            active.session.step(input)
        })) {
            Ok(Ok(step)) => step,
            Ok(Err(source)) => {
                let minigame = active.id;
                self.abort_minigame_to_pre_entry(active);
                return Err(RuntimeError::MinigameFailed {
                    minigame,
                    phase: StepPhase::MinigameStep,
                    source,
                });
            }
            Err(payload) => {
                let minigame = active.id;
                self.abort_minigame_to_pre_entry(active);
                return Err(RuntimeError::MinigamePanicked {
                    minigame,
                    phase: StepPhase::MinigameStep,
                    message: extract_panic_message(payload),
                });
            }
        };

        if step_result.work_units > effective_step_budget {
            let minigame = active.id;
            self.abort_minigame_to_pre_entry(active);
            return Err(RuntimeError::MinigameBudgetExceeded {
                minigame,
                kind: MinigameBudgetKind::WorkUnitsPerStep,
                limit: u64::from(effective_step_budget),
                actual: u64::from(step_result.work_units),
            });
        }

        active.steps_taken = next_steps;
        active.elapsed_ms = next_elapsed_ms;
        let cues = step_result.frame.cues.clone();
        let mg_frame = step_result.frame;

        match step_result.status {
            MinigameStatus::Running => {
                self.active_minigame = Some(active);
                Ok(self.build_output(cues, Vec::new(), Vec::new(), Some(mg_frame)))
            }
            MinigameStatus::Finished(outcome) => {
                let minigame = active.id;
                let apply_result = self.apply_minigame_outcome(minigame, &outcome);
                match apply_result {
                    Ok(mut events) => {
                        events.insert(0, EngineEvent::MinigameFinished { minigame, outcome });
                        self.mode = active.pre_entry_mode;
                        // Commit pre-entry checkpoint so Undo rolls back the entire minigame + outcome.
                        self.rollback.commit_checkpoint(
                            &active.pre_entry_state,
                            active.pre_entry_story,
                            active.pre_entry_frame,
                            active.pre_entry_rendered_menu,
                            active.pre_entry_backlog,
                        );
                        Ok(self.build_output(cues, Vec::new(), events, Some(mg_frame)))
                    }
                    Err(err) => {
                        self.abort_minigame_to_pre_entry(active);
                        Err(err)
                    }
                }
            }
        }
    }

    fn apply_minigame_outcome(
        &mut self,
        minigame: Id,
        outcome: &MinigameOutcome,
    ) -> Result<Vec<EngineEvent>, RuntimeError> {
        // Validate every target variable before mutating: must be a declared known var
        // and NOT owned by actor/world/sim catalogs (to preserve sub-engine invariants).
        for &var in outcome.values.keys() {
            if !self.known_vars.contains(&var) || self.owned_vars.contains(&var) {
                return Err(RuntimeError::MinigameOutcomeForbiddenVar { minigame, var });
            }
        }

        let mut events = Vec::new();
        let mut dispatched = 0usize;

        for (&var, val) in &outcome.values {
            self.state
                .set(var, val.clone())
                .map_err(|source| RuntimeError::Core {
                    phase: StepPhase::MinigameOutcome,
                    context: "minigame_outcome_var",
                    source,
                })?;
        }

        if !outcome.grants.is_empty() {
            let grant_outcome =
                self.sim
                    .grant(&mut self.state, &outcome.grants)
                    .map_err(|source| RuntimeError::Sim {
                        phase: StepPhase::MinigameOutcome,
                        effect: None,
                        achievement: None,
                        source,
                    })?;
            events.push(EngineEvent::GrantApplied(grant_outcome));
        }

        self.dispatch_host_commands(
            &outcome.host_commands,
            StepPhase::MinigameOutcome,
            &mut dispatched,
            &mut events,
        )?;

        self.run_triggers_and_achievements(&mut dispatched, &mut events)?;
        Ok(events)
    }

    fn abort_minigame_to_pre_entry(&mut self, active: ActiveMinigame) {
        let ActiveMinigame {
            session,
            pre_entry_state,
            pre_entry_story,
            pre_entry_frame,
            pre_entry_rendered_menu,
            pre_entry_profile,
            pre_entry_mode,
            pre_entry_backlog,
            ..
        } = active;
        self.state = pre_entry_state;
        let _ = self.story.restore_snapshot(&pre_entry_story);
        self.story.restore_rendered_menu(pre_entry_rendered_menu);
        self.profile = pre_entry_profile;
        self.current_frame = pre_entry_frame;
        self.mode = pre_entry_mode;
        self.backlog = pre_entry_backlog;
        self.active_minigame = None;
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || drop(session)));
    }

    // -----------------------------------------------------------------------
    // Save / Load / Undo / Redo / NewGame
    // -----------------------------------------------------------------------

    fn exec_save(&mut self, slot: u32) -> Result<EngineOutput, RuntimeError> {
        let Some(store) = self.save_store.as_ref() else {
            return Err(RuntimeError::SaveStoreNotConfigured);
        };
        if !self.profile_loaded && store.has_profile() {
            return Err(RuntimeError::ProfileNotLoaded);
        }

        let disk_run_next =
            store
                .next_run_generation(slot)
                .map_err(|source| RuntimeError::Save {
                    phase: StepPhase::Save,
                    source,
                })?;
        let mem_run_gen = self.run_generations.get(&slot).copied().unwrap_or(0);
        let run_gen =
            next_monotonic_gen(disk_run_next, mem_run_gen, vn_save::SlotTarget::Run(slot))?;

        let disk_prof_next =
            store
                .next_profile_generation()
                .map_err(|source| RuntimeError::Save {
                    phase: StepPhase::Save,
                    source,
                })?;
        let prof_gen = next_monotonic_gen(
            disk_prof_next,
            self.profile_generation,
            vn_save::SlotTarget::Profile,
        )?;

        let story_snap = self.story.to_snapshot();
        let saved_backlog: Vec<vn_save::SavedBacklogEntry> = self
            .backlog
            .iter()
            .map(|entry| vn_save::SavedBacklogEntry {
                node: entry.node,
                speaker: entry.speaker,
                face: entry.face,
                text: entry.text,
                text_args: entry.text_args.clone(),
                voice: entry.voice,
            })
            .collect();
        store
            .save_run_with_backlog(
                slot,
                run_gen,
                &self.state,
                &story_snap,
                &saved_backlog,
                &self.interner,
            )
            .map_err(|source| RuntimeError::Save {
                phase: StepPhase::Save,
                source,
            })?;
        self.run_generations.insert(slot, run_gen);

        store
            .save_profile(prof_gen, &self.profile, &self.interner)
            .map_err(|source| RuntimeError::Save {
                phase: StepPhase::Save,
                source,
            })?;
        self.profile_generation = prof_gen;
        self.profile_loaded = true;

        Ok(self.build_output(
            Vec::new(),
            Vec::new(),
            vec![EngineEvent::GameSaved {
                slot,
                generation: run_gen,
                profile_generation: prof_gen,
            }],
            None,
        ))
    }

    fn exec_load(&mut self, slot: u32) -> Result<EngineOutput, RuntimeError> {
        let Some(store) = self.save_store.as_ref() else {
            return Err(RuntimeError::SaveStoreNotConfigured);
        };

        // Load into temporary interner so foreign/corrupt saves never pollute self.interner.
        let mut trial_interner = self.interner.clone();
        let outcome = store
            .load_run(slot, &mut trial_interner)
            .map_err(|source| RuntimeError::Save {
                phase: StepPhase::Load,
                source,
            })?;

        check_no_foreign_interned_names(&self.interner, &trial_interner)?;

        let loaded_state = outcome.data.state;
        let loaded_snap = outcome.data.story;
        let loaded_backlog = outcome.data.backlog;

        // Every variable ID in the loaded state must belong to this game's known variable set.
        for (var_id, _) in loaded_state.iter() {
            if !self.known_vars.contains(&var_id) {
                return Err(RuntimeError::UnknownSaveVariable { var: var_id });
            }
        }

        // Validate StorySnapshot against current Program according to LoadPolicy.
        let mut new_story = match self.config.load_policy {
            LoadPolicy::Strict => StoryMachine::from_snapshot_with_limits(
                self.story.program().clone(),
                &loaded_snap,
                self.config.story_step_limit,
                self.config.story_max_call_depth,
            ),
            LoadPolicy::PatchCompatible => StoryMachine::from_snapshot_compatible_with_limits(
                self.story.program().clone(),
                &loaded_snap,
                self.config.story_step_limit,
                self.config.story_max_call_depth,
            ),
        }
        .map_err(|source| RuntimeError::Story {
            phase: StepPhase::Load,
            source,
        })?;

        let current_hash = self.story.program().content_hash();
        let program_patched = self.config.load_policy == LoadPolicy::PatchCompatible
            && loaded_snap.program_hash != current_hash;

        // Validate scene/anchor consistency with Program.
        validate_loaded_story_position(self.story.program(), &loaded_state, &new_story)?;

        // Reconstruct the resting frame purely from anchor + loaded state (no effects/cues/seen).
        let restored_frame = new_story
            .reconstruct_frame(&loaded_state)
            .map_err(|source| RuntimeError::Story {
                phase: StepPhase::Load,
                source,
            })?;

        // Validate actor, world, and sim state invariants.
        let actor_report = self.actors.validate_state(&loaded_state);
        let world_report = self.world.validate_state(&loaded_state);
        let sim_report = self.sim.validate_state(&loaded_state);
        if !actor_report.is_valid() || !world_report.is_valid() || !sim_report.is_valid() {
            return Err(RuntimeError::SaveStateValidationFailed {
                actor_issues: actor_report.into_issues(),
                world_issues: world_report.into_issues(),
                sim_issues: sim_report.into_issues(),
            });
        }

        // All validation passed — swap atomically.
        let previous_stage = self.state.stage().clone();
        self.state = loaded_state;
        self.story = new_story;
        self.mode = Mode::Story;
        self.active_minigame = None;
        self.current_frame = restored_frame;
        self.rollback.clear();
        self.backlog.clear();
        let cap = self.config.backlog_capacity;
        if cap > 0 {
            let skip = loaded_backlog.len().saturating_sub(cap);
            for entry in loaded_backlog.into_iter().skip(skip) {
                self.backlog.push_back(BacklogEntry {
                    node: entry.node,
                    speaker: entry.speaker,
                    face: entry.face,
                    text: entry.text,
                    text_args: entry.text_args,
                    voice: entry.voice,
                });
            }
        }

        let entry = self.run_generations.entry(slot).or_insert(0);
        *entry = (*entry).max(outcome.generation);

        let cues = stage_restore_cues(&previous_stage, self.state.stage());
        let mut events = vec![EngineEvent::GameLoaded {
            slot,
            generation: outcome.generation,
            source: outcome.source,
            fell_back: outcome.fell_back,
        }];
        if program_patched {
            events.push(EngineEvent::ProgramPatched {
                program: self.story.program().id(),
                saved_hash: loaded_snap.program_hash,
                current_hash,
            });
        }

        Ok(self.build_output(cues, Vec::new(), events, None))
    }

    fn exec_undo(&mut self) -> Result<EngineOutput, RuntimeError> {
        let previous_stage = self.state.stage().clone();
        if let Some(active) = self.active_minigame.take() {
            let minigame = active.id;
            self.abort_minigame_to_pre_entry(active);
            let cues = stage_restore_cues(&previous_stage, self.state.stage());
            return Ok(self.build_output(
                cues,
                Vec::new(),
                vec![EngineEvent::MinigameAborted { minigame }],
                None,
            ));
        }

        let restored = self.rollback.undo(
            &mut self.state,
            &mut self.story,
            &mut self.current_frame,
            &mut self.backlog,
        )?;
        if !restored {
            return Err(RuntimeError::NothingToUndo);
        }

        let cues = stage_restore_cues(&previous_stage, self.state.stage());
        Ok(self.build_output(
            cues,
            Vec::new(),
            vec![EngineEvent::Undone {
                undo_remaining: self.rollback.undo_len(),
                redo_available: self.rollback.redo_len(),
            }],
            None,
        ))
    }

    fn exec_redo(&mut self) -> Result<EngineOutput, RuntimeError> {
        let previous_stage = self.state.stage().clone();
        let restored = self.rollback.redo(
            &mut self.state,
            &mut self.story,
            &mut self.current_frame,
            &mut self.backlog,
        )?;
        if !restored {
            return Err(RuntimeError::NothingToRedo);
        }

        let cues = stage_restore_cues(&previous_stage, self.state.stage());
        Ok(self.build_output(
            cues,
            Vec::new(),
            vec![EngineEvent::Redone {
                undo_remaining: self.rollback.undo_len(),
                redo_available: self.rollback.redo_len(),
            }],
            None,
        ))
    }

    fn exec_new_game(&mut self, seed: u64) -> Result<EngineOutput, RuntimeError> {
        let (trial_state, trial_story) = init_fresh_run(
            self.story.program(),
            &self.actors,
            &self.world,
            &self.sim,
            &self.config,
            seed,
            StepPhase::NewGame,
        )?;

        self.state = trial_state;
        self.story = trial_story;
        self.mode = Mode::Story;
        self.active_minigame = None;
        self.current_frame = None;
        self.rollback.clear();
        self.backlog.clear();

        Ok(self.build_output(
            Vec::new(),
            Vec::new(),
            vec![EngineEvent::NewGameStarted { seed }],
            None,
        ))
    }

    fn build_output(
        &self,
        cues: Vec<Cue>,
        visited: Vec<Id>,
        events: Vec<EngineEvent>,
        minigame_frame: Option<MinigameFrame>,
    ) -> EngineOutput {
        EngineOutput {
            frame: self.current_frame.clone(),
            minigame_frame,
            cues,
            visited,
            events,
            mode: self.mode,
            state_hash: self.state.state_hash(),
        }
    }
}

// ---------------------------------------------------------------------------
// Startup validation & initialization helpers
// ---------------------------------------------------------------------------

fn validate_startup(
    bundle: &ContentBundle,
    config: &EngineConfig,
) -> Result<ValidatedStartup, RuntimeError> {
    let mut issues = Vec::new();

    // 1. Config bounds.
    for (field, reason) in config.validate_bounds() {
        issues.push(StartupIssue::InvalidConfig { field, reason });
    }

    // 2. Owned-variable disjointness across actor / world / sim catalogs.
    let mut owned_owners: BTreeMap<Id, VarCatalogOwner> = BTreeMap::new();

    let mut claim = |var: Id, owner: VarCatalogOwner| {
        if let Some(&first) = owned_owners.get(&var) {
            issues.push(StartupIssue::OwnedVarCollision {
                var,
                first,
                second: owner,
            });
        } else {
            owned_owners.insert(var, owner);
        }
    };

    for actor in bundle.actors.actors() {
        claim(
            actor.outfit_var,
            VarCatalogOwner::Actor(vn_actor::VarOwner::Outfit { actor: actor.id }),
        );
        claim(
            actor.pose_var,
            VarCatalogOwner::Actor(vn_actor::VarOwner::Pose { actor: actor.id }),
        );
        if let Some(loc_var) = actor.location_var {
            claim(
                loc_var,
                VarCatalogOwner::Actor(vn_actor::VarOwner::Location { actor: actor.id }),
            );
        }
        for stat in &actor.stats {
            claim(
                stat.var,
                VarCatalogOwner::Actor(vn_actor::VarOwner::Stat {
                    actor: actor.id,
                    stat: stat.id,
                }),
            );
        }
    }

    if let Some(loc_var) = bundle.world.location_var() {
        claim(
            loc_var,
            VarCatalogOwner::World(vn_world::VarOwner::PlayerLocation),
        );
    }
    for quest in bundle.world.quests() {
        claim(
            quest.stage_var,
            VarCatalogOwner::World(vn_world::VarOwner::QuestStage { quest: quest.id }),
        );
    }
    for trig in bundle.world.triggers() {
        if let Some(fv) = trig.fired_var {
            claim(
                fv,
                VarCatalogOwner::World(vn_world::VarOwner::TriggerFired { trigger: trig.id }),
            );
        }
        if let Some(lfv) = trig.last_fired_var {
            claim(
                lfv,
                VarCatalogOwner::World(vn_world::VarOwner::TriggerLastFired { trigger: trig.id }),
            );
        }
    }

    for cur in bundle.sim.currencies() {
        claim(
            cur.balance_var,
            VarCatalogOwner::Sim(vn_sim::VarOwner::CurrencyBalance { currency: cur.id }),
        );
    }
    for item in bundle.sim.items() {
        claim(
            item.count_var,
            VarCatalogOwner::Sim(vn_sim::VarOwner::ItemCount { item: item.id }),
        );
    }
    for shop in bundle.sim.shops() {
        for entry in &shop.entries {
            if let vn_sim::Stock::Limited { stock_var, .. } = entry.stock {
                claim(
                    stock_var,
                    VarCatalogOwner::Sim(vn_sim::VarOwner::ShopStock {
                        shop: shop.id,
                        item: entry.item,
                    }),
                );
            }
        }
    }

    // 3. Owned-var write protection: reject direct story Set/AddVar on catalog-owned vars.
    let owned_vars: BTreeSet<Id> = owned_owners.keys().copied().collect();
    let story_written_vars = bundle.program.written_vars();
    for &var in &story_written_vars {
        if let Some(&owner) = owned_owners.get(&var) {
            issues.push(StartupIssue::StoryWritesOwnedVar { var, owner });
        }
    }

    // 3b. Collect known global variables (owned ∪ program.written_vars ∪ external_vars).
    // Deliberately excludes program.read_vars (so read typos are caught instead of promoted)
    // and program.local_vars (frame-scoped Let targets and LabelDef formal params cannot be
    // promoted into global World/Sim/Achievement conditions or minigame/save validation).
    let mut known_vars: BTreeSet<Id> = owned_vars.clone();
    for var in story_written_vars {
        known_vars.insert(var);
    }
    for &var in &bundle.external_vars {
        if !var.is_valid() {
            issues.push(StartupIssue::InvalidId {
                context: "ContentBundle",
                field: "external_vars",
            });
        } else {
            known_vars.insert(var);
        }
    }

    // 3c. Verify every variable read by story expressions is declared in known_vars
    // or bound as a frame-local variable (Let target or LabelDef formal parameter).
    let story_local_vars: BTreeSet<Id> = bundle.program.local_vars().into_iter().collect();
    for var in bundle.program.read_vars() {
        if !known_vars.contains(&var) && !story_local_vars.contains(&var) {
            issues.push(StartupIssue::UndeclaredConditionVar {
                var,
                owner: ConditionOwner::Story,
            });
        }
    }

    // 4. Achievements: cap, unique IDs, valid fields, reward validation, condition vars.
    if bundle.achievements.len() > MAX_ACHIEVEMENTS {
        issues.push(StartupIssue::LimitExceeded {
            kind: "achievements",
            limit: MAX_ACHIEVEMENTS,
            actual: bundle.achievements.len(),
        });
    }
    let mut seen_achievements = BTreeSet::new();
    let mut canonical_achievements = Vec::with_capacity(bundle.achievements.len());
    for ach in &bundle.achievements {
        if !ach.id.is_valid() {
            issues.push(StartupIssue::InvalidId {
                context: "AchievementDef",
                field: "id",
            });
            continue;
        }
        if !ach.title_key.is_valid() {
            issues.push(StartupIssue::InvalidId {
                context: "AchievementDef",
                field: "title_key",
            });
        }
        if !seen_achievements.insert(ach.id) {
            issues.push(StartupIssue::DuplicateAchievementId {
                achievement: ach.id,
            });
        } else {
            canonical_achievements.push(ach.clone());
        }

        for grant in &ach.reward {
            validate_achievement_grant(ach.id, *grant, &bundle.sim, &mut issues);
        }

        for var in ach.condition.referenced_vars() {
            if !known_vars.contains(&var) {
                issues.push(StartupIssue::UndeclaredConditionVar {
                    var,
                    owner: ConditionOwner::Achievement(ach.id),
                });
            }
        }
    }
    canonical_achievements.sort_by_key(|a| a.id);

    // 5. Condition variable declaration check for world and sim catalogs.
    for &var in bundle.world.condition_vars() {
        if !known_vars.contains(&var) {
            issues.push(StartupIssue::UndeclaredConditionVar {
                var,
                owner: ConditionOwner::World,
            });
        }
    }
    for &var in bundle.sim.condition_vars() {
        if !known_vars.contains(&var) {
            issues.push(StartupIssue::UndeclaredConditionVar {
                var,
                owner: ConditionOwner::Sim,
            });
        }
    }

    // 6. Required host effects must be registered.
    let mut checked_effects = BTreeSet::new();
    for &effect in &bundle.required_effects {
        if !effect.is_valid() {
            issues.push(StartupIssue::InvalidId {
                context: "ContentBundle",
                field: "required_effects",
            });
        } else if checked_effects.insert(effect) && !bundle.host_registry.contains(effect) {
            issues.push(StartupIssue::MissingRequiredEffect { effect });
        }
    }

    // 7. Scheduled actor IDs must exist in ActorCatalog.
    let mut checked_sched_actors = BTreeSet::new();
    for entry in bundle.world.schedules() {
        if checked_sched_actors.insert(entry.actor) && bundle.actors.actor(entry.actor).is_none() {
            issues.push(StartupIssue::UnknownScheduleActor { actor: entry.actor });
        }
    }

    // 8. Trigger command IDs must be registered and accept `None` arg.
    for trig in bundle.world.triggers() {
        match bundle.host_registry.arg_kind(trig.command) {
            None => issues.push(StartupIssue::UnknownTriggerCommand {
                trigger: trig.id,
                command: trig.command,
            }),
            Some(expected) if !expected.accepts_none() => {
                issues.push(StartupIssue::TriggerCommandRequiresArg {
                    trigger: trig.id,
                    command: trig.command,
                    expected,
                });
            }
            Some(_) => {}
        }
    }

    // 9. Actor default locations must exist in WorldCatalog when locations are configured.
    if bundle.world.location_count() > 0 {
        for actor in bundle.actors.actors() {
            if let Some(loc) = actor.default_location {
                if bundle.world.location(loc).is_none() {
                    issues.push(StartupIssue::UnknownActorDefaultLocation {
                        actor: actor.id,
                        location: loc,
                    });
                }
            }
        }
    }

    // 10. Every known variable must resolve in the bundle Interner so saves cannot fail.
    for &var in &known_vars {
        if bundle.interner.resolve(var).is_none() {
            issues.push(StartupIssue::MissingInternedName {
                context: "known_var",
                id: var,
            });
        }
    }

    if !issues.is_empty() {
        return Err(RuntimeError::StartupValidation { issues });
    }

    Ok(ValidatedStartup {
        achievements: canonical_achievements,
        owned_vars,
        known_vars,
    })
}

fn validate_achievement_grant(
    achievement: Id,
    grant: Grant,
    sim: &SimCatalog,
    issues: &mut Vec<StartupIssue>,
) {
    match grant {
        Grant::Currency { currency, amount } => {
            if !currency.is_valid() {
                issues.push(StartupIssue::InvalidAchievementReward {
                    achievement,
                    reason: "reward currency ID is invalid (0)".to_string(),
                });
            } else if let Some(def) = sim.currency(currency) {
                if amount <= 0 {
                    issues.push(StartupIssue::InvalidAchievementReward {
                        achievement,
                        reason: format!(
                            "reward currency id={} amount must be >= 1, got {amount}",
                            currency.raw()
                        ),
                    });
                } else if amount > def.max_balance {
                    issues.push(StartupIssue::InvalidAchievementReward {
                        achievement,
                        reason: format!(
                            "reward currency id={} amount {amount} exceeds max_balance {}",
                            currency.raw(),
                            def.max_balance
                        ),
                    });
                }
            } else {
                issues.push(StartupIssue::InvalidAchievementReward {
                    achievement,
                    reason: format!("unknown reward currency id={}", currency.raw()),
                });
            }
        }
        Grant::Item { item, qty } => {
            if !item.is_valid() {
                issues.push(StartupIssue::InvalidAchievementReward {
                    achievement,
                    reason: "reward item ID is invalid (0)".to_string(),
                });
            } else if let Some(def) = sim.item(item) {
                if qty == 0 {
                    issues.push(StartupIssue::InvalidAchievementReward {
                        achievement,
                        reason: format!("reward item id={} qty must be >= 1", item.raw()),
                    });
                } else if qty > def.max_stack {
                    issues.push(StartupIssue::InvalidAchievementReward {
                        achievement,
                        reason: format!(
                            "reward item id={} qty {qty} exceeds max_stack {}",
                            item.raw(),
                            def.max_stack
                        ),
                    });
                }
            } else {
                issues.push(StartupIssue::InvalidAchievementReward {
                    achievement,
                    reason: format!("unknown reward item id={}", item.raw()),
                });
            }
        }
    }
}

fn init_fresh_run(
    program: &Program,
    actors: &ActorCatalog,
    world: &WorldCatalog,
    sim: &SimCatalog,
    config: &EngineConfig,
    seed: u64,
    phase: StepPhase,
) -> Result<(GameState, StoryMachine), RuntimeError> {
    let mut trial_state = GameState::new(seed);
    actors
        .initialize_all(&mut trial_state)
        .map_err(|source| RuntimeError::Actor {
            phase,
            effect: None,
            source,
        })?;
    world
        .initialize(&mut trial_state)
        .map_err(|source| RuntimeError::World {
            phase,
            effect: None,
            source,
        })?;
    sim.initialize(&mut trial_state)
        .map_err(|source| RuntimeError::Sim {
            phase,
            effect: None,
            achievement: None,
            source,
        })?;
    let trial_story = StoryMachine::with_limits(
        program.clone(),
        config.story_step_limit,
        config.story_max_call_depth,
    )
    .map_err(|source| RuntimeError::Story { phase, source })?;
    Ok((trial_state, trial_story))
}

fn next_monotonic_gen(
    disk_next: u64,
    last_mem_gen: u64,
    target: vn_save::SlotTarget,
) -> Result<u64, RuntimeError> {
    let mem_next = last_mem_gen.checked_add(1).ok_or(RuntimeError::Save {
        phase: StepPhase::Save,
        source: vn_save::SaveError::GenerationOverflow { target },
    })?;
    Ok(disk_next.max(mem_next))
}

fn check_no_foreign_interned_names(
    engine_interner: &Interner,
    trial_interner: &Interner,
) -> Result<(), RuntimeError> {
    if trial_interner.len() > engine_interner.len() {
        let first_foreign = trial_interner
            .entries()
            .nth(engine_interner.len())
            .unwrap_or("<unknown>")
            .to_string();
        return Err(RuntimeError::ForeignSaveVariable {
            name: first_foreign,
        });
    }
    Ok(())
}

fn validate_loaded_story_position(
    program: &Program,
    state: &GameState,
    machine: &StoryMachine,
) -> Result<(), RuntimeError> {
    match (state.scene(), state.anchor()) {
        (None, None) => {
            if machine.call_depth() > 0 {
                return Err(RuntimeError::SaveStoryStateMismatch {
                    reason: "unstarted story state cannot have a non-empty call stack",
                });
            }
            if machine.is_ended() {
                return Err(RuntimeError::SaveStoryStateMismatch {
                    reason: "unstarted story state cannot be ended",
                });
            }
            Ok(())
        }
        (None, Some(_)) => Err(RuntimeError::SaveStoryStateMismatch {
            reason: "loaded state has an anchor without a scene",
        }),
        (Some(scene), anchor) => {
            if scene != program.id() {
                return Err(RuntimeError::Story {
                    phase: StepPhase::Load,
                    source: vn_story::StoryError::ProgramMismatch {
                        expected: program.id(),
                        found: Some(scene),
                    },
                });
            }
            if let Some(node) = anchor {
                if !program.contains(node) {
                    return Err(RuntimeError::Story {
                        phase: StepPhase::Load,
                        source: vn_story::StoryError::UnknownNode { node },
                    });
                }
            }
            Ok(())
        }
    }
}

fn extract_panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

/// Builds deterministic presentation restore cues synchronizing a renderer from `previous`
/// to `restored` (`HideAll` when clearing previous actors, `Background`, `Show` per actor
/// in ascending `Id` order, `StopAudio` for stopped channels, and `Audio` for active channels).
fn stage_restore_cues(previous: &StageState, restored: &StageState) -> Vec<Cue> {
    if previous.is_empty() && restored.is_empty() {
        return Vec::new();
    }
    let mut cues = Vec::new();
    if !previous.actors().is_empty() {
        cues.push(Cue::HideAll);
    }
    if let Some(asset) = restored.background() {
        cues.push(Cue::Background { asset });
    }
    for (&actor, entry) in restored.actors() {
        cues.push(Cue::Show {
            actor,
            asset: entry.asset,
            layer: entry.layer,
            x: entry.x,
            y: entry.y,
        });
    }
    for &channel in previous.audio().keys() {
        if !restored.audio().contains_key(&channel) {
            cues.push(Cue::StopAudio { channel });
        }
    }
    for (&channel, &cue) in restored.audio() {
        cues.push(Cue::Audio { channel, cue });
    }
    cues
}
