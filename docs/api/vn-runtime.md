# `vn-runtime` API Summary

- **Version:** `0.1.0`
- **Purpose:** Deterministic headless orchestrator for the Marko VN Engine
- **Workspace dependencies:** `vn-core`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim`
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-runtime/src/lib.rs` | `vn-runtime` — Deterministic headless orchestrator for the Marko VN Engine. |
| `bundle` | `crates/vn-runtime/src/bundle.rs` | Immutable content bundle passed to [`crate::Engine::new`]. |
| `config` | `crates/vn-runtime/src/config.rs` | Runtime configuration, policies, and explicit safety/capacity caps. |
| `engine` | `crates/vn-runtime/src/engine.rs` | Core [`Engine`] orchestrator: startup validation, atomic fixed-order stepping, presence join, achievements, minigames, paired rollback, and save/load coordination. |
| `error` | `crates/vn-runtime/src/error.rs` | Structured typed errors with `std::error::Error::source()` chaining and phase context. |
| `host` | `crates/vn-runtime/src/host.rs` | Host-command registry, argument schemas, execution context, and sub-engine built-ins. |
| `minigame` | `crates/vn-runtime/src/minigame.rs` | Deterministic headless minigame extension contract (`extension-model.md` Layer 2). |
| `rollback` | `crates/vn-runtime/src/rollback.rs` | Paired rollback synchronizing [`vn_state::Rollback`] with [`vn_story::StorySnapshot`], resting [`vn_story::Frame`], cached rendered-menu snapshots, and dialogue backlog. |
| `types` | `crates/vn-runtime/src/types.rs` | Plain-data bridge types: modes, commands, events, outputs, backlog, achievements, and presence. |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const DEFAULT_MAX_COMMANDS_PER_STEP: usize = 256` | `config` | Default maximum total host commands dispatched in a single [`crate::Engine::step`] (combining story-emitted host commands, trigger commands, and minigame outcome commands). |
| `pub const MAX_COMMANDS_PER_STEP_CAP: usize = 4_096` | `config` | Upper ceiling for configurable `max_commands_per_step`. |
| `pub const DEFAULT_MINIGAME_STEP_BUDGET: u32 = 1_000` | `config` | Default maximum self-reported work units a minigame may consume in a single input step. |
| `pub const DEFAULT_MINIGAME_MAX_STEPS: u64 = 100_000` | `config` | Default maximum total input steps permitted in a single minigame session. |
| `pub const DEFAULT_BACKLOG_CAPACITY: usize = 100` | `config` | Default capacity of the dialogue backlog ring buffer. |
| `pub const MAX_BACKLOG_CAPACITY: usize = 1_000` | `config` | Maximum configurable capacity of the dialogue backlog ring buffer. |
| `pub const MAX_ACHIEVEMENTS: usize = 1_024` | `config` | Maximum number of achievement definitions permitted in a content bundle. |
| `pub const MAX_HOST_HANDLERS: usize = 1_024` | `config` | Maximum number of registered host-command handlers in a [`crate::HostRegistry`]. |
| `pub const MAX_MINIGAMES: usize = 256` | `config` | Maximum number of registered minigame factories in a [`crate::MinigameRegistry`]. |
| `pub const AUTOSAVE_SLOT: u32 = 0` | `config` | Conventional autosave slot index (`slot-0.sav`). |
| `pub const VOICE_CHANNEL_NAME: &str = "voice"` | `config` | Canonical interned channel name used when emitting voice cues for `Say` frames. |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `struct` | `ContentBundle` | `bundle` | Complete content bundle required to construct an [`crate::Engine`]. |
| `struct` | `ContentBundleBuilder` | `bundle` | Ergonomic builder for [`ContentBundle`]. |
| `enum` | `CheckpointPolicy` | `config` | Controls which commands record a paired rollback checkpoint. |
| `enum` | `PresencePolicy` | `config` | Controls precedence when joining an actor's explicit placement (`vn-actor`) with their world schedule (`vn-world`). |
| `enum` | `AchievementRewardPolicy` | `config` | Controls behavior when an unlocked achievement's reward grant fails due to inventory or currency capacity limits (`InventoryFull` / `CurrencyCapExceeded`). |
| `enum` | `LoadPolicy` | `config` | Controls how [`crate::Engine`] validates a saved [`vn_story::StorySnapshot`] when the loaded [`vn_story::Program::content_hash`] differs from the save's hash. |
| `struct` | `EngineConfig` | `config` | Configuration for an [`crate::Engine`] instance. |
| `struct` | `Engine` | `engine` | Deterministic headless orchestrator owning one running game instance. |
| `enum` | `StepPhase` | `error` | Execution phase in which a [`RuntimeError`] occurred. |
| `enum` | `VarCatalogOwner` | `error` | Identifies which catalog owns a `GameState` variable during startup collision reporting. |
| `enum` | `ConditionOwner` | `error` | Identifies which subsystem referenced an undeclared condition variable. |
| `enum` | `StartupIssue` | `error` | Individual cross-catalog or configuration defect collected at startup. |
| `enum` | `RegistryError` | `error` | Registration error returned by [`crate::HostRegistry`] and [`crate::MinigameRegistry`]. |
| `enum` | `MinigameError` | `error` | Error returned by a [`crate::MinigameFactory`] or [`crate::MinigameSession`]. |
| `enum` | `MinigameBudgetKind` | `error` | Which minigame budget cap was exceeded. |
| `enum` | `RuntimeError` | `error` | Unified typed error returned by [`crate::Engine`] construction, stepping, and queries. |
| `enum` | `ArgKind` | `host` | Argument schema declared by a [`HostHandler`] and enforced by [`crate::Engine`] prior to handler execution. |
| `struct` | `HostContext` | `host` | Execution context passed to [`HostHandler::execute`]. |
| `trait` | `HostHandler` | `host` | Trait implemented by all engine-side host-command handlers. |
| `struct` | `HostRegistry` | `host` | Registry mapping host effect [`Id`]s to validated, `Send` [`HostHandler`]s. |
| `struct` | `MinigameSpec` | `minigame` | Declarative execution limits for a registered minigame. |
| `enum` | `PointerAction` | `minigame` | Pointer input action for generic minigame input events. |
| `enum` | `MinigameInput` | `minigame` | Plain-data generic input event forwarded to an active [`MinigameSession`]. |
| `struct` | `MinigameFrame` | `minigame` | Plain-data frame emitted by a [`MinigameSession`] for the shell/UI to render. |
| `struct` | `MinigameOutcome` | `minigame` | Plain-data outcome returned when a [`MinigameSession`] finishes. |
| `enum` | `MinigameStatus` | `minigame` | Lifecycle status returned by [`MinigameSession::step`]. |
| `struct` | `MinigameStep` | `minigame` | Result of a single [`MinigameSession::step`] call. |
| `trait` | `MinigameSession` | `minigame` | A live, deterministic, headless minigame session owned by [`crate::Engine`]. |
| `trait` | `MinigameFactory` | `minigame` | Factory registered in [`MinigameRegistry`] that constructs a [`MinigameSession`] from plain-data entry parameters and a deterministically forked [`Rng`]. |
| `struct` | `MinigameRegistry` | `minigame` | Registry mapping minigame [`Id`]s to their [`MinigameFactory`] implementations. |
| `enum` | `Mode` | `types` | Active execution mode of [`crate::Engine`]. |
| `struct` | `BacklogEntry` | `types` | One recorded dialogue or narration entry in the engine's backlog ring buffer. |
| `struct` | `AchievementDef` | `types` | Static achievement definition included in a [`crate::ContentBundle`]. |
| `struct` | `ActorPresence` | `types` | Result of joining an actor's world schedule with their explicit placement. |
| `enum` | `DeferredRewardReason` | `types` | Reason an achievement's reward grant was deferred under [`crate::AchievementRewardPolicy::DeferOnRewardFailure`]. |
| `enum` | `EngineCommand` | `types` | Bridge-friendly, plain-data command accepted by [`crate::Engine::step`]. |
| `enum` | `EngineEvent` | `types` | Plain-data fact emitted in execution order as part of [`EngineOutput`]. |
| `struct` | `EngineOutput` | `types` | Complete plain-data output returned by every successful [`crate::Engine::step`]. |

## Public Free Functions

- `pub fn decode_id(raw: i64) -> Option<Id>` (`host`) — Decodes an [`Id`] from a `Value::Int` payload (`1..=u32::MAX`).
- `pub fn fork_rng(parent: &mut Rng, minigame_id: Id) -> Rng` (`minigame`) — Deterministically forks a child [`Rng`] stream from `parent` for `minigame_id`.

## Trait Methods

### `trait HostHandler`

- `fn arg_kind(&self) -> ArgKind` — Argument schema validated by the runtime before [`Self::execute`] is called.
- `fn execute( &self, ctx: &mut HostContext<'_>, effect: Id, arg: Option<Value>, ) -> Result<Vec<EngineEvent>, RuntimeError>` — Executes the host effect with a single optional argument and returns any resulting [`EngineEvent`]s.
- `fn execute_named( &self, ctx: &mut HostContext<'_>, effect: Id, args: &BTreeMap<Id, Value>, ) -> Result<Vec<EngineEvent>, RuntimeError>` — Executes the host effect with the full named argument map (`BTreeMap<Id, Value>`).

### `trait MinigameFactory`

- `fn spec(&self) -> MinigameSpec` — Optional declarative execution limits enforced by [`crate::Engine`] for sessions created by this factory.
- `fn create( &self, params: &BTreeMap<Id, Value>, rng: Rng, ) -> Result<Box<dyn MinigameSession>, MinigameError>` — Creates a new minigame session.

### `trait MinigameSession`

- `fn step(&mut self, input: MinigameInput) -> Result<MinigameStep, MinigameError>` — Advances the minigame by one input event.

## Type Methods

### `ArgKind`

- `pub const fn accepts_none(self) -> bool` — Returns `true` if `None` satisfies this schema (required for world trigger commands).
- `pub fn validate(self, arg: Option<&Value>) -> Result<(), Option<&'static str>>` — Validates `arg` against this schema.

### `ContentBundle`

- `pub fn builder(program: Program, interner: Interner) -> ContentBundleBuilder` — Starts building a [`ContentBundle`] from a compiled [`Program`] and its [`Interner`].

### `ContentBundleBuilder`

- `pub fn actors(mut self, actors: ActorCatalog) -> Self` — Sets the [`ActorCatalog`].
- `pub fn world(mut self, world: WorldCatalog) -> Self` — Sets the [`WorldCatalog`].
- `pub fn sim(mut self, sim: SimCatalog) -> Self` — Sets the [`SimCatalog`].
- `pub fn with_achievement(mut self, achievement: AchievementDef) -> Self` — Appends an [`AchievementDef`].
- `pub fn achievements(mut self, achievements: Vec<AchievementDef>) -> Self` — Sets all achievement definitions.
- `pub fn with_external_var(mut self, var: Id) -> Self` — Appends an explicitly declared external variable ID.
- `pub fn external_vars(mut self, vars: Vec<Id>) -> Self` — Sets all explicitly declared external variable IDs.
- `pub fn with_required_effect(mut self, effect: Id) -> Self` — Appends a required host effect ID.
- `pub fn required_effects(mut self, effects: Vec<Id>) -> Self` — Sets all required host effect IDs.
- `pub fn host_registry(mut self, registry: HostRegistry) -> Self` — Sets the [`HostRegistry`].
- `pub fn minigame_registry(mut self, registry: MinigameRegistry) -> Self` — Sets the [`MinigameRegistry`].
- `pub fn build(self) -> ContentBundle` — Finalizes the [`ContentBundle`].

### `Engine`

- `pub fn new( bundle: ContentBundle, config: EngineConfig, seed: u64, ) -> Result<Self, RuntimeError>` — Validates `bundle` and `config`, initializes fresh catalog state with `seed`, and returns a ready [`Engine`] in [`Mode::Story`].
- `pub fn with_save_store( bundle: ContentBundle, config: EngineConfig, seed: u64, save_store: SaveStore, ) -> Result<Self, RuntimeError>` — Validates `bundle` and `config`, attaches `save_store`, initializes fresh catalog state with `seed`, and returns a ready [`Engine`] in [`Mode::Story`].
- `pub fn attach_save_store(&mut self, store: SaveStore)` — Attaches or replaces the [`SaveStore`] used by `Save`/`Load` and profile persistence.
- `pub const fn state(&self) -> &GameState` — Read-only access to the live [`GameState`].
- `pub const fn profile(&self) -> &PersistentProfile` — Read-only access to the cross-run [`PersistentProfile`].
- `pub const fn interner(&self) -> &Interner` — Read-only access to the bundle [`Interner`].
- `pub const fn mode(&self) -> Mode` — Active [`Mode`] of the engine.
- `pub const fn config(&self) -> &EngineConfig` — Active [`EngineConfig`].
- `pub const fn voice_channel(&self) -> Id` — Interned channel [`Id`] used when emitting voice audio cues (`"voice"`).
- `pub const fn actors(&self) -> &ActorCatalog` — Read-only access to [`ActorCatalog`].
- `pub const fn world(&self) -> &WorldCatalog` — Read-only access to [`WorldCatalog`].
- `pub const fn sim(&self) -> &SimCatalog` — Read-only access to [`SimCatalog`].
- `pub const fn program(&self) -> &Program` — Read-only access to the loaded story [`Program`].
- `pub const fn current_frame(&self) -> Option<&Frame>` — Current resting story [`Frame`], if any.
- `pub const fn stage(&self) -> &StageState` — Read-only access to the tracked presentation [`StageState`] (background, actors, audio).
- `pub const fn backlog(&self) -> &VecDeque<BacklogEntry>` — Read-only access to the dialogue backlog ring buffer (oldest to newest).
- `pub fn backlog_len(&self) -> usize` — Number of entries currently stored in the dialogue backlog ring buffer.
- `pub fn state_hash(&self) -> u64` — Deterministic 64-bit hash of the live [`GameState`].
- `pub fn can_undo(&self) -> bool` — Returns `true` if `Undo` can currently restore a prior checkpoint (or abort a minigame).
- `pub fn can_redo(&self) -> bool` — Returns `true` if `Redo` can currently re-apply an undone checkpoint.
- `pub fn undo_len(&self) -> usize` — Number of paired undo checkpoints currently buffered.
- `pub fn redo_len(&self) -> usize` — Number of paired redo checkpoints currently buffered.
- `pub fn effective_location(&self, actor: Id) -> Result<ActorPresence, RuntimeError>` — Computes an actor's scheduled, explicitly placed, and effective location under [`EngineConfig::presence_policy`]. Pure query — performs no mutation.
- `pub fn actors_present(&self, location: Id) -> Result<Vec<ActorPresence>, RuntimeError>` — Returns all actors whose effective location equals `location` under [`EngineConfig::presence_policy`], in ascending actor ID order. Pure query.
- `pub fn save_profile(&mut self) -> Result<u64, RuntimeError>` — Persists [`PersistentProfile`] to the attached [`SaveStore`] with a strictly monotonic generation counter, returning the written generation.
- `pub fn load_profile(&mut self) -> Result<LoadOutcome<()>, RuntimeError>` — Loads and validates [`PersistentProfile`] from the attached [`SaveStore`].
- `pub fn step(&mut self, command: EngineCommand) -> Result<EngineOutput, RuntimeError>` — Executes one atomic engine command in the current [`Mode`].

### `EngineCommand`

- `pub const fn name(&self) -> &'static str` — Static human-readable command name used in structured mode-violation errors.

### `HostContext`

- `pub fn interner(&self) -> &Interner` — Read-only access to the bundle [`Interner`].
- `pub fn actors(&self) -> &ActorCatalog` — Read-only access to [`ActorCatalog`].
- `pub fn world(&self) -> &WorldCatalog` — Read-only access to [`WorldCatalog`].
- `pub fn sim(&self) -> &SimCatalog` — Read-only access to [`SimCatalog`].
- `pub fn state(&self) -> &GameState` — Read-only access to live [`GameState`].
- `pub fn state_mut(&mut self) -> &mut GameState` — Mutable access to live [`GameState`] (rolled back atomically if the step fails).
- `pub fn profile(&self) -> &PersistentProfile` — Read-only access to [`PersistentProfile`].
- `pub fn profile_mut(&mut self) -> &mut PersistentProfile` — Mutable access to [`PersistentProfile`] (rolled back atomically if the step fails).
- `pub const fn phase(&self) -> StepPhase` — Current execution phase (`HostDispatch`, `TriggerDispatch`, or `MinigameOutcome`).

### `HostRegistry`

- `pub fn new() -> Self` — Creates an empty host-command registry.
- `pub fn register<H>(&mut self, effect: Id, handler: H) -> Result<&mut Self, RegistryError> where H: HostHandler + 'static,` — Registers a [`HostHandler`] under `effect`.
- `pub fn register_fn<F>( &mut self, effect: Id, arg_kind: ArgKind, func: F, ) -> Result<&mut Self, RegistryError> where F: Fn(&mut HostContext<'_>, Id, Option<Value>) -> Result<Vec<EngineEvent>, RuntimeError> + Send + 'static,` — Convenience helper to register a closure handler with an explicit [`ArgKind`].
- `pub fn contains(&self, effect: Id) -> bool` — Returns `true` if `effect` is registered.
- `pub fn arg_kind(&self, effect: Id) -> Option<ArgKind>` — Returns the declared [`ArgKind`] for `effect`, if registered.
- `pub fn len(&self) -> usize` — Returns the number of registered handlers.
- `pub fn is_empty(&self) -> bool` — Returns `true` if no handlers are registered.
- `pub fn effect_ids(&self) -> impl ExactSizeIterator<Item = Id> + '_` — Returns registered effect IDs in ascending order.
- `pub fn register_named_fn<F>(&mut self, effect: Id, func: F) -> Result<&mut Self, RegistryError> where F: Fn( &mut HostContext<'_>, Id, &BTreeMap<Id, Value>, ) -> Result<Vec<EngineEvent>, RuntimeError> + Send + 'static,` — Convenience helper to register a multi-argument closure handler (`ArgKind::Named`).
- `pub fn register_std_builtins( &mut self, interner: &mut Interner, ) -> Result<&mut Self, RegistryError>` — Registers all canonical `std.*` multi-argument built-in handlers, interning their effect names into `interner`.
- `pub fn with_std_builtins(interner: &mut Interner) -> Result<Self, RegistryError>` — Creates a new [`HostRegistry`] pre-populated with all canonical `std.*` multi-argument built-in handlers.

### `MinigameRegistry`

- `pub fn new() -> Self` — Creates an empty minigame registry.
- `pub fn register<F>(&mut self, id: Id, factory: F) -> Result<&mut Self, RegistryError> where F: MinigameFactory + 'static,` — Registers a minigame factory under `id`.
- `pub fn contains(&self, id: Id) -> bool` — Returns `true` if a minigame with `id` is registered.
- `pub fn spec(&self, id: Id) -> Option<MinigameSpec>` — Returns the declarative [`MinigameSpec`] for `id`, if registered.
- `pub fn len(&self) -> usize` — Returns the number of registered minigames.
- `pub fn is_empty(&self) -> bool` — Returns `true` if no minigames are registered.
- `pub fn ids(&self) -> impl ExactSizeIterator<Item = Id> + '_` — Returns registered minigame IDs in ascending order.
