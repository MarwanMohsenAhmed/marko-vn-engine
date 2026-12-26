# `vn-world` API Summary

- **Version:** `0.1.0`
- **Purpose:** Deterministic locations, navigation, schedules, quest graphs, and condition triggers over GameState for the Marko VN Engine
- **Workspace dependencies:** `vn-core`, `vn-state`
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-world/src/lib.rs` | `vn-world` — Deterministic world simulation sub-engine for the Marko VN Engine. |
| `catalog` | `crates/vn-world/src/catalog.rs` | Immutable, validated world content definitions and [`WorldCatalog`]. |
| `error` | `crates/vn-world/src/error.rs` | Typed build-time ([`CatalogError`]) and runtime ([`WorldError`]) errors. |
| `ops` | `crates/vn-world/src/ops.rs` | Live-state world operations over [`vn_state::GameState`] and pure schedule queries. |
| `time` | `crates/vn-world/src/time.rs` | Pure logical-clock time helpers and the 7-day [`DayMask`] bitmask. |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const MAX_LOCATIONS: usize = 512` | `catalog` | Maximum number of locations permitted in a single [`WorldCatalog`]. |
| `pub const MAX_EXITS_PER_LOCATION: usize = 32` | `catalog` | Maximum number of directed exits permitted on a single location. |
| `pub const MAX_SCHEDULE_ENTRIES: usize = 4_096` | `catalog` | Maximum number of schedule entries permitted in a single [`WorldCatalog`]. |
| `pub const MAX_QUESTS: usize = 512` | `catalog` | Maximum number of quests permitted in a single [`WorldCatalog`]. |
| `pub const MAX_STAGES_PER_QUEST: usize = 64` | `catalog` | Maximum number of stages permitted on a single quest. |
| `pub const MAX_TRIGGERS: usize = 1_024` | `catalog` | Maximum number of condition triggers permitted in a single [`WorldCatalog`]. |
| `pub const MAX_CLUES: usize = 512` | `catalog` | Maximum number of clues permitted in a single [`WorldCatalog`]. |
| `pub const MAX_TAGS_PER_CLUE: usize = 32` | `catalog` | Maximum number of tags permitted on a single [`ClueDef`]. |
| `pub const DAYS_PER_WEEK: u8 = 7` | `time` | Number of weekdays in a repeating logical week. |
| `pub const MAX_MINUTE_OF_DAY: u16 = (MINUTES_PER_DAY as u16) - 1` | `time` | Maximum valid minute-of-day (`23:59` = `1439`). |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `struct` | `ExitDef` | `catalog` | A directed travel edge from one location to another. |
| `struct` | `LocationDef` | `catalog` | An immutable world location definition. |
| `struct` | `ScheduleEntry` | `catalog` | A recurring time-of-day schedule window placing an opaque actor at a location. |
| `struct` | `QuestStage` | `catalog` | A single stage node in a quest's directed stage graph. |
| `struct` | `QuestDef` | `catalog` | An immutable quest definition backed by a `GameState` [`vn_core::Value::Id`] stage variable. |
| `struct` | `TriggerDef` | `catalog` | A condition trigger that emits an opaque host command when its condition holds. |
| `struct` | `ClueDef` | `catalog` | An immutable clue/evidence definition registered in [`WorldCatalog`]. |
| `struct` | `WorldCatalogBuilder` | `catalog` | Fluent builder for constructing a validated [`WorldCatalog`]. |
| `struct` | `WorldCatalog` | `catalog` | Validated, immutable catalog of world locations, schedules, quests, and triggers. |
| `enum` | `WorldLimitKind` | `error` | Identifies which catalog capacity cap was exceeded during [`crate::WorldCatalog`] construction. |
| `enum` | `VarOwner` | `error` | Identifies which world entity owns a declared `GameState` variable [`Id`]. |
| `enum` | `CatalogError` | `error` | Build-time validation error returned when constructing a [`crate::WorldCatalog`]. |
| `enum` | `WorldField` | `error` | Identifies which live-state world field caused a runtime error. |
| `enum` | `WorldError` | `error` | Runtime error returned by live-state operations over [`vn_state::GameState`]. |
| `struct` | `InitOutcome` | `ops` | Result of initializing world variables into [`GameState`]. |
| `struct` | `ChangeOutcome` | `ops` | Outcome of a discrete field mutation (`set_location`, `advance_quest`). |
| `struct` | `EvaluatedExit` | `ops` | An outgoing exit from a location with its unlock condition evaluated against live state. |
| `struct` | `TravelOutcome` | `ops` | Outcome of a successful [`WorldCatalog::travel`] call. |
| `struct` | `FiredTrigger` | `ops` | Output emitted when a condition trigger fires during [`WorldCatalog::evaluate_triggers`]. |
| `struct` | `StateValidationReport` | `ops` | Collect-all diagnostic report produced by [`WorldCatalog::validate_state`]. |
| `struct` | `DayMask` | `time` | Seven-bit weekday bitmask (`bit 0` = weekday 0, ..., `bit 6` = weekday 6). |

## Public Free Functions

- `pub const fn minute_of_day(clock: &Clock) -> u16` (`time`) — Returns the elapsed minute within the current day (`0..=1439`).
- `pub const fn day_index(clock: &Clock) -> u64` (`time`) — Returns the 0-based elapsed day index (`0` during `Clock::day() == 1`).
- `pub const fn weekday(clock: &Clock) -> u8` (`time`) — Returns the 0-based weekday index (`0..=6`), where elapsed day `0` is weekday `0`.
- `pub fn advance_to_time(clock: &Clock, target_minute_of_day: u16) -> CoreResult<Clock>` (`time`) — Pure helper that advances `clock` forward to the next occurrence of `target_minute_of_day` (`0..=1439`).
- `pub fn advance_day(clock: &Clock, target_minute_of_day: u16) -> CoreResult<Clock>` (`time`) — Pure helper that advances `clock` to the next day (`day_index(clock) + 1`) at `target_minute_of_day` (`0..=1439`).

## Type Methods

### `ClueDef`

- `pub fn has_tag(&self, tag: Id) -> bool` — Returns `true` if `tag` is attached to this clue (binary search on canonicalized tags).

### `DayMask`

- `pub const fn from_bits(bits: u8) -> Option<Self>` — Constructs a [`DayMask`] from raw bits, returning `None` if bit 7 is set (`bits > 0x7F`).
- `pub const fn from_weekday(weekday: u8) -> Option<Self>` — Constructs a single-day mask for `weekday` (`0..=6`), returning `None` if `weekday >= 7`.
- `pub const fn bits(self) -> u8` — Returns the underlying 7-bit mask (`0..=127`).
- `pub const fn is_empty(self) -> bool` — Returns `true` if no weekdays are set.
- `pub const fn contains(self, weekday: u8) -> bool` — Returns `true` if `weekday` (`0..=6`) is set in this mask (`false` for `weekday >= 7`).
- `pub const fn union(self, other: Self) -> Self` — Returns a new mask with `self` and `other` combined (bitwise OR).

### `LocationDef`

- `pub fn find_exit(&self, to: Id) -> Option<&ExitDef>` — Looks up a direct outgoing exit to `to` by binary search on canonicalized exits.

### `QuestDef`

- `pub fn find_stage(&self, stage: Id) -> Option<&QuestStage>` — Looks up a stage definition by ID using binary search on canonicalized stages.

### `QuestStage`

- `pub fn is_terminal(&self) -> bool` — Returns `true` if this stage has no outgoing transitions.
- `pub fn can_transition_to(&self, target: Id) -> bool` — Returns `true` if `target` is a declared outgoing transition from this stage.

### `ScheduleEntry`

- `pub const fn is_active(&self, weekday: u8, minute_of_day: u16) -> bool` — Returns `true` if this schedule entry is active at `(weekday, minute_of_day)`.

### `StateValidationReport`

- `pub fn is_valid(&self) -> bool` — Returns `true` if no validation issues were found.
- `pub fn len(&self) -> usize` — Returns the number of validation issues found.
- `pub fn is_empty(&self) -> bool` — Returns `true` if no validation issues were found.
- `pub fn issues(&self) -> &[WorldError]` — Returns all collected validation issues in deterministic order.
- `pub fn into_issues(self) -> Vec<WorldError>` — Consumes the report and returns the collected issues.
- `pub fn into_result(self) -> Result<(), Vec<WorldError>>` — Converts the report into `Ok(())` when valid or `Err(issues)` when invalid.

### `WorldCatalog`

- `pub fn empty() -> Self` — Creates an empty, valid [`WorldCatalog`] with no locations, schedules, quests, or triggers.
- `pub fn builder() -> WorldCatalogBuilder` — Returns a new [`WorldCatalogBuilder`].
- `pub fn from_parts( location_var: Option<Id>, default_location: Option<Id>, raw_locations: Vec<LocationDef>, raw_schedules: Vec<ScheduleEntry>, raw_quests: Vec<QuestDef>, raw_triggers: Vec<TriggerDef>, ) -> Result<Self, CatalogError>` — Validates and canonicalizes raw world definitions (without clues) into an immutable [`WorldCatalog`].
- `pub fn from_parts_with_clues( location_var: Option<Id>, default_location: Option<Id>, raw_locations: Vec<LocationDef>, raw_schedules: Vec<ScheduleEntry>, raw_quests: Vec<QuestDef>, raw_triggers: Vec<TriggerDef>, raw_clues: Vec<ClueDef>, ) -> Result<Self, CatalogError>` — Validates and canonicalizes raw world definitions (including clues) into an immutable [`WorldCatalog`].
- `pub const fn content_hash(&self) -> u64` — Returns the deterministic, domain-separated 64-bit content hash of this catalog.
- `pub const fn location_var(&self) -> Option<Id>` — Returns the `GameState` variable ID storing the player's current location, if configured.
- `pub const fn default_location(&self) -> Option<Id>` — Returns the player's default starting location ID, if configured.
- `pub fn location_count(&self) -> usize` — Returns the number of locations in the catalog.
- `pub fn location(&self, id: Id) -> Option<&LocationDef>` — Looks up a validated [`LocationDef`] by its [`Id`].
- `pub fn locations(&self) -> impl ExactSizeIterator<Item = &LocationDef>` — Iterates over all validated [`LocationDef`]s in ascending [`Id`] order.
- `pub fn schedules(&self) -> &[ScheduleEntry]` — Returns all validated [`ScheduleEntry`] items in canonical order.
- `pub fn schedule_for(&self, actor: Id) -> &[ScheduleEntry]` — Returns all validated [`ScheduleEntry`] items for a specific `actor` in canonical order.
- `pub fn quest_count(&self) -> usize` — Returns the number of quests in the catalog.
- `pub fn quest(&self, id: Id) -> Option<&QuestDef>` — Looks up a validated [`QuestDef`] by its [`Id`].
- `pub fn quest_stage_def(&self, quest: Id, stage: Id) -> Option<&QuestStage>` — Looks up a specific [`QuestStage`] definition by `(quest, stage)` IDs.
- `pub fn quests(&self) -> impl ExactSizeIterator<Item = &QuestDef>` — Iterates over all validated [`QuestDef`]s in ascending [`Id`] order.
- `pub fn trigger_count(&self) -> usize` — Returns the number of triggers in the catalog.
- `pub fn trigger(&self, id: Id) -> Option<&TriggerDef>` — Looks up a validated [`TriggerDef`] by its [`Id`].
- `pub fn triggers(&self) -> impl ExactSizeIterator<Item = &TriggerDef>` — Iterates over all validated [`TriggerDef`]s in deterministic ascending [`Id`] order.
- `pub fn clue_count(&self) -> usize` — Returns the number of clues in the catalog.
- `pub fn clue(&self, id: Id) -> Option<&ClueDef>` — Looks up a validated [`ClueDef`] by its [`Id`].
- `pub fn clues(&self) -> impl ExactSizeIterator<Item = &ClueDef>` — Iterates over all validated [`ClueDef`]s in deterministic ascending [`Id`] order.
- `pub fn owned_vars(&self) -> &[Id]` — Returns every `GameState` variable [`Id`] owned/written by this catalog (`location_var`, quest `stage_var`s, trigger `fired_var`s and `last_fired_var`s), sorted in ascending [`Id`] order without duplicates.
- `pub fn condition_vars(&self) -> &[Id]` — Returns every `GameState` variable [`Id`] read by exit or trigger condition expressions, sorted in ascending [`Id`] order without duplicates.
- `pub fn referenced_vars(&self) -> &[Id]` — Returns the union of [`Self::owned_vars`] and [`Self::condition_vars`], sorted in ascending [`Id`] order without duplicates.
- `pub fn unreachable_quest_stages(&self) -> Vec<(Id, Id)>` — Returns all `(quest_id, stage_id)` pairs that are not reachable from their quest's `entry_stage` along declared `next` edges, in ascending `(quest, stage)` order.
- `pub fn initialize(&self, state: &mut GameState) -> Result<InitOutcome, WorldError>` — Atomically initializes all world-owned variables in `state`, writing defaults **only** for missing variables.
- `pub fn current_location(&self, state: &GameState) -> Result<Id, WorldError>` — Reads the player's current location [`Id`] from `state` without mutating it.
- `pub fn set_location( &self, state: &mut GameState, to: Id, ) -> Result<ChangeOutcome<Id>, WorldError>` — Teleports the player directly to `to` (story/runtime use), returning the previous and new location IDs without advancing [`Clock`].
- `pub fn exits_from( &self, state: &GameState, location: Id, ) -> Result<Vec<EvaluatedExit>, WorldError>` — Evaluates every outgoing exit from `location` against `state`, returning them in deterministic ascending destination [`Id`] order.
- `pub fn travel(&self, state: &mut GameState, to: Id) -> Result<TravelOutcome, WorldError>` — Travels from the player's current location along a direct unlocked exit to `to`, advancing [`Clock`] by the exit's travel minutes and updating `location_var`.
- `pub fn scheduled_location(&self, actor: Id, clock: &Clock) -> Option<Id>` — Returns the location where `actor` is scheduled to be at `clock`, or `None` if unscheduled.
- `pub fn actors_scheduled_at(&self, location: Id, clock: &Clock) -> Vec<Id>` — Returns all actors scheduled at `location` at `clock` in deterministic ascending [`Id`] order.
- `pub fn quest_stage(&self, state: &GameState, quest: Id) -> Result<Id, WorldError>` — Reads the current stage [`Id`] of `quest` from `state` without mutating it.
- `pub fn quest_stage_info( &self, state: &GameState, quest: Id, ) -> Result<&QuestStage, WorldError>` — Reads the current [`QuestStage`] definition (for UI title/objective keys) of `quest`.
- `pub fn quest_is_terminal(&self, state: &GameState, quest: Id) -> Result<bool, WorldError>` — Returns `true` if `quest` is currently at a terminal stage (empty `next`).
- `pub fn advance_quest( &self, state: &mut GameState, quest: Id, to_stage: Id, ) -> Result<ChangeOutcome<Id>, WorldError>` — Advances `quest` from its current stage to `to_stage` along a declared `next` edge, returning the previous and new stage IDs.
- `pub fn evaluate_triggers( &self, state: &mut GameState, ) -> Result<Vec<FiredTrigger>, WorldError>` — Evaluates all condition triggers in deterministic ascending trigger [`Id`] order as an atomic pass.
- `pub fn discover_clue(&self, state: &mut GameState, clue: Id) -> Result<bool, WorldError>` — Marks `clue` as discovered in `state` (idempotent).
- `pub fn has_clue(&self, state: &GameState, clue: Id) -> Result<bool, WorldError>` — Returns `true` if `clue` has been discovered in `state`.
- `pub fn clue_count_by_tag(&self, state: &GameState, tag: Id) -> Result<usize, WorldError>` — Counts how many discovered clues in `state` carry `tag`.
- `pub fn validate_state(&self, state: &GameState) -> StateValidationReport` — Validates all world-owned variables in `state`, collecting every issue in deterministic order (player location, then quests in ascending ID order, then triggers in ascending ID order).

### `WorldCatalogBuilder`

- `pub fn new() -> Self` — Creates an empty builder.
- `pub fn location_var(mut self, var: Id) -> Self` — Sets the `GameState` variable ID that stores the player's current location.
- `pub fn default_location(mut self, location: Id) -> Self` — Sets the player's initial default location ID.
- `pub fn with_location(mut self, location: LocationDef) -> Self` — Appends a location definition in a fluent builder chain.
- `pub fn push_location(&mut self, location: LocationDef) -> &mut Self` — Appends a location definition by mutable reference.
- `pub fn with_schedule(mut self, entry: ScheduleEntry) -> Self` — Appends a schedule entry in a fluent builder chain.
- `pub fn push_schedule(&mut self, entry: ScheduleEntry) -> &mut Self` — Appends a schedule entry by mutable reference.
- `pub fn with_quest(mut self, quest: QuestDef) -> Self` — Appends a quest definition in a fluent builder chain.
- `pub fn push_quest(&mut self, quest: QuestDef) -> &mut Self` — Appends a quest definition by mutable reference.
- `pub fn with_trigger(mut self, trigger: TriggerDef) -> Self` — Appends a trigger definition in a fluent builder chain.
- `pub fn push_trigger(&mut self, trigger: TriggerDef) -> &mut Self` — Appends a trigger definition by mutable reference.
- `pub fn with_clue(mut self, clue: ClueDef) -> Self` — Appends a clue definition in a fluent builder chain.
- `pub fn push_clue(&mut self, clue: ClueDef) -> &mut Self` — Appends a clue definition by mutable reference.
- `pub fn build(self) -> Result<WorldCatalog, CatalogError>` — Validates all definitions and builds an immutable [`WorldCatalog`].
