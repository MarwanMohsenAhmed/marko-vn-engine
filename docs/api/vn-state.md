# `vn-state` API Summary

- **Version:** `0.1.0`
- **Purpose:** Unified deterministic simulation state, persistent profile, atomic rollback, and snapshot DTOs for the Marko VN Engine
- **Workspace dependencies:** `vn-core`
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-state/src/lib.rs` | `vn-state` — Unified deterministic simulation state, persistent profile, atomic rollback, and primitive snapshot DTOs for the Marko VN Engine. |
| `profile` | `crates/vn-state/src/profile.rs` | Cross-run persistent player profile ([`PersistentProfile`]). |
| `rollback` | `crates/vn-state/src/rollback.rs` | Atomic [`GameState`] rollback ring buffer with redo stack. |
| `snapshot` | `crates/vn-state/src/snapshot.rs` | Plain-data snapshot DTOs for [`GameState`], [`StageState`], and [`PersistentProfile`]. |
| `stage` | `crates/vn-state/src/stage.rs` | Deterministic presentation stage state ([`StageState`] and [`StageActor`]). |
| `state` | `crates/vn-state/src/state.rs` | Unified per-run deterministic simulation state ([`GameState`]). |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const DEFAULT_ROLLBACK_CAPACITY: usize = 10` | `rollback` | Default maximum number of retained rollback snapshots. |
| `pub const MIN_ROLLBACK_CAPACITY: usize = 1` | `rollback` | Minimum valid rollback capacity. |
| `pub const MAX_ROLLBACK_CAPACITY: usize = 64` | `rollback` | Maximum valid rollback capacity. |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `struct` | `PersistentProfile` | `profile` | Persistent player data shared across playthroughs. |
| `struct` | `Rollback` | `rollback` | Bounded ring buffer of full [`GameState`] snapshots with a redo stack. |
| `struct` | `StageActorSnapshot` | `snapshot` | Plain-data snapshot DTO for a single visible actor on stage. |
| `struct` | `StageStateSnapshot` | `snapshot` | Plain-data export/import DTO for [`StageState`]. |
| `struct` | `GameStateSnapshot` | `snapshot` | Plain-data export/import DTO for [`GameState`]. |
| `struct` | `PersistentProfileSnapshot` | `snapshot` | Plain-data export/import DTO for [`PersistentProfile`]. |
| `struct` | `StageActor` | `stage` | Presentation state of a single actor currently visible on the stage. |
| `struct` | `StageState` | `stage` | Deterministic presentation stage state owned by [`crate::GameState`]. |
| `struct` | `GameState` | `state` | Unified, serializable simulation state for a single playthrough. |

## Type Methods

### `GameState`

- `pub fn new(seed: u64) -> Self` — Creates a fresh simulation state from a 64-bit RNG `seed`.
- `pub fn from_parts( variables: BTreeMap<Id, Value>, clock: Clock, rng: Rng, scene: Option<Id>, anchor: Option<Id>, stage: StageState, clues: BTreeSet<Id>, ) -> Result<Self>` — Constructs a `GameState` from explicit components, validating all [`Id`] invariants.
- `pub fn from_snapshot(snapshot: &GameStateSnapshot) -> Result<Self>` — Reconstructs a `GameState` from a primitive [`GameStateSnapshot`], rejecting corrupt or hostile data.
- `pub fn to_snapshot(&self) -> GameStateSnapshot` — Exports this state into a plain-data [`GameStateSnapshot`] with variables sorted in ascending [`Id`] order.
- `pub const fn clock(&self) -> &Clock` — Returns a shared reference to the logical simulation [`Clock`].
- `pub fn clock_mut(&mut self) -> &mut Clock` — Returns a mutable reference to the logical simulation [`Clock`].
- `pub const fn rng(&self) -> &Rng` — Returns a shared reference to the deterministic [`Rng`].
- `pub fn rng_mut(&mut self) -> &mut Rng` — Returns a mutable reference to the deterministic [`Rng`].
- `pub const fn scene(&self) -> Option<Id>` — Returns the current scene [`Id`], or `None` if unset.
- `pub fn set_scene(&mut self, scene: Option<Id>) -> Result<()>` — Sets or clears the current scene [`Id`].
- `pub const fn anchor(&self) -> Option<Id>` — Returns the current anchor [`Id`], or `None` if unset.
- `pub fn set_anchor(&mut self, anchor: Option<Id>) -> Result<()>` — Sets or clears the current anchor [`Id`].
- `pub fn set_position(&mut self, scene: Option<Id>, anchor: Option<Id>) -> Result<()>` — Atomically updates both `scene` and `anchor` after validating both IDs.
- `pub const fn stage(&self) -> &StageState` — Returns a shared reference to the deterministic presentation [`StageState`].
- `pub fn stage_mut(&mut self) -> &mut StageState` — Returns a mutable reference to the deterministic presentation [`StageState`].
- `pub fn add_clue(&mut self, clue: Id) -> Result<bool>` — Adds `clue` to the run's discovered clue set.
- `pub fn remove_clue(&mut self, clue: Id) -> bool` — Removes `clue` from the discovered clue set, returning `true` if it was present.
- `pub fn has_clue(&self, clue: Id) -> bool` — Returns `true` if `clue` is in the discovered clue set.
- `pub fn clue_count(&self) -> usize` — Returns the number of discovered clues in this run.
- `pub fn clues(&self) -> impl ExactSizeIterator<Item = Id> + '_` — Iterates over all discovered clue [`Id`]s in deterministic ascending order.
- `pub fn get(&self, id: Id) -> Option<&Value>` — Looks up the value bound to `id`, returning `None` if absent.
- `pub fn set(&mut self, id: Id, value: Value) -> Result<Option<Value>>` — Inserts or replaces the value bound to `id`, returning the previous value if any.
- `pub fn remove(&mut self, id: Id) -> Option<Value>` — Removes the variable bound to `id`, returning its previous value if present.
- `pub fn contains(&self, id: Id) -> bool` — Returns `true` if a variable with `id` is currently stored.
- `pub fn len(&self) -> usize` — Returns the number of stored variables.
- `pub fn is_empty(&self) -> bool` — Returns `true` if no variables are stored.
- `pub fn iter(&self) -> impl ExactSizeIterator<Item = (Id, &Value)>` — Iterates over all stored variables in deterministic ascending [`Id`] order.
- `pub fn get_int(&self, id: Id) -> Result<i64>` — Returns the `i64` stored at `id`.
- `pub fn get_bool(&self, id: Id) -> Result<bool>` — Returns the `bool` stored at `id`.
- `pub fn get_float(&self, id: Id) -> Result<f64>` — Returns the finite `f64` stored at `id`.
- `pub fn get_str(&self, id: Id) -> Result<&str>` — Returns the string slice stored at `id`.
- `pub fn get_id(&self, id: Id) -> Result<Id>` — Returns the [`Id`] stored at `id`.
- `pub fn set_id(&mut self, id: Id, value: Id) -> Result<Option<Value>>` — Stores a validated [`Id`] value at variable `id`, returning the previous value if any.
- `pub fn add_int(&mut self, id: Id, delta: i64) -> Result<i64>` — Adds `delta` to the integer variable at `id` using checked arithmetic, storing and returning the updated value.
- `pub fn state_hash(&self) -> u64` — Computes a deterministic, platform-independent 64-bit hash covering all simulation state: clock minutes, RNG state, scene, anchor, and all variables in ascending [`Id`] order.

### `GameStateSnapshot`

- `pub fn from_state(state: &GameState) -> Self` — Exports a [`GameState`] into a canonically ordered `GameStateSnapshot`.
- `pub fn to_state(&self) -> Result<GameState>` — Validates and imports this snapshot into a [`GameState`].

### `PersistentProfile`

- `pub fn new() -> Self` — Creates an empty persistent profile.
- `pub fn from_parts( seen_anchors: BTreeSet<(Id, Id)>, achievements: BTreeSet<Id>, variables: BTreeMap<Id, Value>, completed_playthroughs: u32, ) -> Result<Self>` — Constructs a `PersistentProfile` from explicit components, validating all [`Id`]s.
- `pub fn from_snapshot(snapshot: &PersistentProfileSnapshot) -> Result<Self>` — Reconstructs a `PersistentProfile` from a primitive [`PersistentProfileSnapshot`], rejecting corrupt or hostile data.
- `pub fn to_snapshot(&self) -> PersistentProfileSnapshot` — Exports this profile into a plain-data [`PersistentProfileSnapshot`] with canonically sorted sets and variables.
- `pub fn mark_seen(&mut self, program: Id, anchor: Id) -> Result<bool>` — Marks `(program, anchor)` as seen (monotonic; never undone by rollback).
- `pub fn has_seen(&self, program: Id, anchor: Id) -> bool` — Returns `true` if `(program, anchor)` has been seen in any playthrough.
- `pub fn seen_count(&self) -> usize` — Returns the number of distinct seen `(program, anchor)` pairs.
- `pub fn seen_anchors(&self) -> impl ExactSizeIterator<Item = (Id, Id)> + '_` — Iterates over all seen `(program, anchor)` [`Id`] pairs in deterministic ascending order.
- `pub fn seen_anchors_for_program(&self, program: Id) -> impl Iterator<Item = Id> + '_` — Iterates over all seen anchor [`Id`]s for `program` in deterministic ascending order.
- `pub fn unlock_achievement(&mut self, achievement: Id) -> Result<bool>` — Unlocks `achievement` (monotonic; never undone by rollback).
- `pub fn has_achievement(&self, achievement: Id) -> bool` — Returns `true` if `achievement` has been unlocked.
- `pub fn achievement_count(&self) -> usize` — Returns the number of unlocked achievements.
- `pub fn achievements(&self) -> impl ExactSizeIterator<Item = Id> + '_` — Iterates over all unlocked achievement [`Id`]s in deterministic ascending order.
- `pub fn get(&self, id: Id) -> Option<&Value>` — Looks up a persistent variable by `id`.
- `pub fn set(&mut self, id: Id, value: Value) -> Result<Option<Value>>` — Sets or replaces a persistent variable, returning its previous value if any.
- `pub fn remove(&mut self, id: Id) -> Option<Value>` — Removes a persistent variable, returning its previous value if present.
- `pub fn contains(&self, id: Id) -> bool` — Returns `true` if a persistent variable with `id` is stored.
- `pub fn var_len(&self) -> usize` — Returns the number of stored persistent variables.
- `pub fn iter_vars(&self) -> impl ExactSizeIterator<Item = (Id, &Value)>` — Iterates over all persistent variables in deterministic ascending [`Id`] order.
- `pub fn get_int(&self, id: Id) -> Result<i64>` — Returns the `i64` stored at persistent variable `id`.
- `pub fn get_bool(&self, id: Id) -> Result<bool>` — Returns the `bool` stored at persistent variable `id`.
- `pub fn get_float(&self, id: Id) -> Result<f64>` — Returns the finite `f64` stored at persistent variable `id`.
- `pub fn get_str(&self, id: Id) -> Result<&str>` — Returns the string slice stored at persistent variable `id`.
- `pub fn get_id(&self, id: Id) -> Result<Id>` — Returns the [`Id`] stored at persistent variable `id`.
- `pub fn set_id(&mut self, id: Id, value: Id) -> Result<Option<Value>>` — Stores a validated [`Id`] value at persistent variable `id`.
- `pub fn add_int(&mut self, id: Id, delta: i64) -> Result<i64>` — Adds `delta` to the integer persistent variable at `id` using checked arithmetic.
- `pub const fn completed_playthroughs(&self) -> u32` — Returns the number of completed playthroughs.
- `pub fn record_completed_playthrough(&mut self) -> Result<u32>` — Increments the completed playthrough counter by 1, returning the new count or [`Error::IntegerOverflow`] if already at `u32::MAX`.
- `pub fn profile_hash(&self) -> u64` — Computes a deterministic, platform-independent 64-bit hash of the profile.

### `PersistentProfileSnapshot`

- `pub fn from_profile(profile: &PersistentProfile) -> Self` — Exports a [`PersistentProfile`] into a canonically ordered `PersistentProfileSnapshot`.
- `pub fn to_profile(&self) -> Result<PersistentProfile>` — Validates and imports this snapshot into a [`PersistentProfile`].

### `Rollback`

- `pub fn new() -> Self` — Creates a rollback buffer with [`DEFAULT_ROLLBACK_CAPACITY`] (`10`).
- `pub fn with_capacity(capacity: usize) -> Result<Self>` — Creates a rollback buffer with an explicit `capacity` in `1..=64`.
- `pub const fn capacity(&self) -> usize` — Returns the configured maximum snapshot capacity.
- `pub fn checkpoint(&mut self, state: &GameState)` — Saves a full clone of `state` as the latest undo checkpoint.
- `pub fn undo(&mut self, state: &mut GameState) -> bool` — Restores the most recent checkpoint into `state`, pushing the replaced state onto the redo stack.
- `pub fn redo(&mut self, state: &mut GameState) -> bool` — Re-applies the most recently undone state into `state`, pushing the replaced state back onto the undo stack.
- `pub fn can_undo(&self) -> bool` — Returns `true` if at least one undo checkpoint is available.
- `pub fn can_redo(&self) -> bool` — Returns `true` if at least one redo state is available.
- `pub fn undo_len(&self) -> usize` — Returns the number of snapshots currently available for undo.
- `pub fn redo_len(&self) -> usize` — Returns the number of states currently available for redo.
- `pub fn clear_redo(&mut self)` — Discards all pending redo history while keeping undo checkpoints intact.
- `pub fn clear(&mut self)` — Discards all undo checkpoints and redo history.

### `StageActor`

- `pub fn new(asset: Id, layer: i32, x: i32, y: i32) -> Result<Self>` — Constructs a validated [`StageActor`], rejecting [`Id::INVALID`] for `asset`.

### `StageState`

- `pub fn new() -> Self` — Creates an empty stage with no background, no actors, and no active audio.
- `pub fn from_parts( background: Option<Id>, actors: BTreeMap<Id, StageActor>, audio: BTreeMap<Id, Id>, ) -> Result<Self>` — Constructs a [`StageState`] from explicit components after validating all [`Id`]s.
- `pub const fn background(&self) -> Option<Id>` — Returns the current background asset [`Id`], or `None` if unset.
- `pub fn set_background(&mut self, background: Option<Id>) -> Result<()>` — Sets or clears the current background asset [`Id`].
- `pub fn actor(&self, actor: Id) -> Option<&StageActor>` — Returns the visible [`StageActor`] entry for `actor`, if currently shown.
- `pub const fn actors(&self) -> &BTreeMap<Id, StageActor>` — Returns all currently visible actors in deterministic ascending [`Id`] order.
- `pub fn show_actor(&mut self, actor: Id, entry: StageActor) -> Result<Option<StageActor>>` — Shows or updates `actor` on stage, returning any previous [`StageActor`] entry.
- `pub fn hide_actor(&mut self, actor: Id) -> Option<StageActor>` — Hides `actor`, returning its previous [`StageActor`] entry if present.
- `pub fn hide_all_actors(&mut self)` — Hides all currently visible actors.
- `pub fn audio_cue(&self, channel: Id) -> Option<Id>` — Returns the active audio cue [`Id`] on `channel`, if any.
- `pub const fn audio(&self) -> &BTreeMap<Id, Id>` — Returns all active audio `channel -> cue` bindings in deterministic ascending [`Id`] order.
- `pub fn set_audio(&mut self, channel: Id, cue: Id) -> Result<Option<Id>>` — Binds `channel` to `cue`, returning the previous cue on that channel if any.
- `pub fn stop_audio(&mut self, channel: Id) -> Option<Id>` — Stops playback on `channel`, returning the stopped cue [`Id`] if any.
- `pub fn stop_all_audio(&mut self)` — Stops playback on all audio channels.
- `pub fn clear(&mut self)` — Clears background, visible actors, and active audio channels.
- `pub fn is_empty(&self) -> bool` — Returns `true` if background is unset and both `actors` and `audio` are empty.
- `pub fn state_hash(&self) -> u64` — Computes a deterministic, platform-independent 64-bit hash of this stage state.

### `StageStateSnapshot`

- `pub fn from_stage(stage: &StageState) -> Self` — Exports a [`StageState`] into a canonically ordered `StageStateSnapshot`.
- `pub fn to_stage(&self) -> Result<StageState>` — Validates and imports this snapshot into a [`StageState`].
