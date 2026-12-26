# `vn-actor` API Summary

- **Version:** `0.1.0`
- **Purpose:** Deterministic character definitions, paper-doll appearance resolution, and bounded stats over GameState for the Marko VN Engine
- **Workspace dependencies:** `vn-core`, `vn-state`
- **External dependencies:** None (`std`-only)

## Modules

| Module | Source | Summary |
| --- | --- | --- |
| `lib` | `crates/vn-actor/src/lib.rs` | `vn-actor` — Deterministic character sub-engine for the Marko VN Engine. |
| `appearance` | `crates/vn-actor/src/appearance.rs` | Bridge-facing appearance resolution output types. |
| `catalog` | `crates/vn-actor/src/catalog.rs` | Immutable, validated actor content definitions and [`ActorCatalog`]. |
| `error` | `crates/vn-actor/src/error.rs` | Typed build-time ([`CatalogError`]) and runtime ([`ActorError`]) errors. |
| `ops` | `crates/vn-actor/src/ops.rs` | Live-state actor operations over [`vn_state::GameState`]. |

## Public Constants

| Constant | Module | Summary |
| --- | --- | --- |
| `pub const MAX_ACTORS: usize = 256` | `catalog` | Maximum number of actors permitted in a single [`ActorCatalog`]. |
| `pub const MAX_OUTFITS_PER_ACTOR: usize = 128` | `catalog` | Maximum number of outfits permitted on a single actor. |
| `pub const MAX_LAYERS_PER_OUTFIT: usize = 6` | `catalog` | Maximum number of paper-doll layers permitted on a single outfit. |
| `pub const MAX_POSES_PER_ACTOR: usize = 128` | `catalog` | Maximum number of poses permitted on a single actor. |
| `pub const MAX_STATS_PER_ACTOR: usize = 64` | `catalog` | Maximum number of numeric stats permitted on a single actor. |

## Public Types & Traits

| Kind | Type | Module | Summary |
| --- | --- | --- | --- |
| `struct` | `ResolvedLayer` | `appearance` | A single paper-doll layer in resolved draw order. |
| `struct` | `Appearance` | `appearance` | Pure, plain-data snapshot of an actor's resolved visual appearance. |
| `struct` | `LayerDef` | `catalog` | A single paper-doll visual layer belonging to an [`OutfitDef`]. |
| `struct` | `OutfitDef` | `catalog` | An outfit definition consisting of an ID and its paper-doll layer stack. |
| `struct` | `PoseDef` | `catalog` | A pose definition pairing a pose ID with its base sprite/pose asset ID. |
| `struct` | `StatDef` | `catalog` | A bounded integer stat definition backed by a `GameState` variable. |
| `struct` | `ActorDef` | `catalog` | Immutable definition of a character/actor and its live-state variable bindings. |
| `struct` | `ActorCatalogBuilder` | `catalog` | Builder for constructing a validated [`ActorCatalog`]. |
| `struct` | `ActorCatalog` | `catalog` | Validated, immutable catalog of actor definitions. |
| `enum` | `CatalogLimitKind` | `error` | Identifies which catalog size cap was exceeded during [`crate::ActorCatalog`] construction. |
| `enum` | `VarOwner` | `error` | Identifies which actor field or stat declared a variable [`Id`]. |
| `enum` | `CatalogError` | `error` | Build-time validation error returned when constructing an [`crate::ActorCatalog`]. |
| `enum` | `ActorField` | `error` | Identifies which live-state field of an actor caused a runtime error. |
| `enum` | `ActorError` | `error` | Runtime error returned by live-state operations over [`vn_state::GameState`]. |
| `struct` | `InitOutcome` | `ops` | Result of initializing one or more actors into [`GameState`]. |
| `struct` | `ChangeOutcome` | `ops` | Outcome of a field mutation (`set_outfit`, `set_pose`, `set_location`). |
| `struct` | `StatChange` | `ops` | Outcome of a bounded stat mutation (`set_stat`, `add_stat`). |
| `struct` | `StateValidationReport` | `ops` | Collect-all diagnostic report produced by [`ActorCatalog::validate_state`]. |

## Type Methods

### `ActorCatalog`

- `pub fn empty() -> Self` — Creates an empty, valid [`ActorCatalog`].
- `pub fn builder() -> ActorCatalogBuilder` — Returns a new [`ActorCatalogBuilder`].
- `pub fn new(input: impl IntoIterator<Item = ActorDef>) -> Result<Self, CatalogError>` — Validates and canonicalizes a collection of [`ActorDef`]s into an immutable catalog.
- `pub const fn content_hash(&self) -> u64` — Returns the deterministic, domain-separated 64-bit content hash of this catalog.
- `pub fn len(&self) -> usize` — Returns the number of actors in the catalog.
- `pub fn is_empty(&self) -> bool` — Returns `true` if the catalog contains no actors.
- `pub fn actor(&self, id: Id) -> Option<&ActorDef>` — Looks up a validated [`ActorDef`] by its [`Id`].
- `pub fn actors(&self) -> impl ExactSizeIterator<Item = &ActorDef>` — Iterates over all validated [`ActorDef`]s in deterministic ascending [`Id`] order.
- `pub fn referenced_vars(&self) -> &[Id]` — Returns every `GameState` variable [`Id`] read or written by this catalog, sorted in ascending [`Id`] order without duplicates.
- `pub fn initialize_actor( &self, state: &mut GameState, actor: Id, ) -> Result<InitOutcome, ActorError>` — Initializes a single actor's variables in `state`, writing defaults **only** for missing variables.
- `pub fn initialize_all(&self, state: &mut GameState) -> Result<InitOutcome, ActorError>` — Initializes every actor in the catalog into `state` atomically.
- `pub fn get_outfit(&self, state: &GameState, actor: Id) -> Result<Id, ActorError>` — Reads the actor's current outfit [`Id`] from `state` without mutating it.
- `pub fn set_outfit( &self, state: &mut GameState, actor: Id, outfit: Id, ) -> Result<ChangeOutcome<Id>, ActorError>` — Updates the actor's current outfit in `state`, returning the previous and new outfit IDs.
- `pub fn get_pose(&self, state: &GameState, actor: Id) -> Result<Id, ActorError>` — Reads the actor's current pose [`Id`] from `state` without mutating it.
- `pub fn set_pose( &self, state: &mut GameState, actor: Id, pose: Id, ) -> Result<ChangeOutcome<Id>, ActorError>` — Updates the actor's current pose in `state`, returning the previous and new pose IDs.
- `pub fn get_location(&self, state: &GameState, actor: Id) -> Result<Option<Id>, ActorError>` — Reads the actor's current location (`Some(Id)` or `None` for "nowhere") from `state`.
- `pub fn set_location( &self, state: &mut GameState, actor: Id, location: Option<Id>, ) -> Result<ChangeOutcome<Option<Id>>, ActorError>` — Updates the actor's current location in `state` (`None` represents "nowhere" via `Value::Null`).
- `pub fn get_stat(&self, state: &GameState, actor: Id, stat: Id) -> Result<i64, ActorError>` — Reads a bounded integer stat from `state`, rejecting missing, wrong-type, or out-of-range stored values without mutating or clamping them.
- `pub fn set_stat( &self, state: &mut GameState, actor: Id, stat: Id, value: i64, ) -> Result<StatChange, ActorError>` — Sets a bounded integer stat in `state`, clamping `value` to `[min, max]` and reporting whether clamping occurred.
- `pub fn add_stat( &self, state: &mut GameState, actor: Id, stat: Id, delta: i64, ) -> Result<StatChange, ActorError>` — Adds `delta` to a bounded integer stat using exact overflow-free `i128` arithmetic, clamping the result to `[min, max]` and reporting whether clamping occurred.
- `pub fn resolve_appearance( &self, state: &GameState, actor: Id, ) -> Result<Appearance, ActorError>` — Purely resolves an actor's current [`Appearance`] from `state`.
- `pub fn validate_state(&self, state: &GameState) -> StateValidationReport` — Validates every actor's variables in `state`, collecting all issues in deterministic ascending actor/field order.

### `ActorCatalogBuilder`

- `pub fn new() -> Self` — Creates an empty builder.
- `pub fn push(&mut self, actor: ActorDef) -> &mut Self` — Appends an actor definition by mutable reference.
- `pub fn with_actor(mut self, actor: ActorDef) -> Self` — Appends an actor definition in a fluent builder chain.
- `pub fn build(self) -> Result<ActorCatalog, CatalogError>` — Validates all definitions and constructs an immutable [`ActorCatalog`].

### `StatDef`

- `pub const fn span(&self) -> u64` — Returns the exact unsigned width `max - min` without overflow across the full `i64` range.
- `pub const fn contains(&self, value: i64) -> bool` — Returns `true` if `value` lies within `[self.min, self.max]`.

### `StateValidationReport`

- `pub fn is_valid(&self) -> bool` — Returns `true` if no validation issues were found.
- `pub fn len(&self) -> usize` — Returns the number of validation issues found.
- `pub fn is_empty(&self) -> bool` — Returns `true` if no validation issues were found.
- `pub fn issues(&self) -> &[ActorError]` — Returns all collected validation issues in deterministic actor/field order.
- `pub fn into_issues(self) -> Vec<ActorError>` — Consumes the report and returns the collected issues.
- `pub fn into_result(self) -> Result<(), Vec<ActorError>>` — Converts the report into `Ok(())` when valid or `Err(issues)` when invalid.
