# Library 5 Brief — `vn-actor` (Neon implementation task)

You are Neon, implementing one library of the Marko VN Engine, a
deterministic, headless-first visual-novel / life-sim engine in Rust.
Argue with this brief before implementing: if a decision below is wrong,
say so in `REPORT.md` and implement the better design, documenting the
deviation and why. Previous libraries caught real defects this way and
the deviations were accepted.

## Context you must respect

Already built and verified (source zips attached, use as path
dependencies exactly as given):

- `vn-core`: `Id` (1-based, `Id::INVALID` = 0, `from_raw` rejects 0),
  `Interner`, `Value::{Null,Bool,Int,Float(FiniteF64),Str}`,
  `StateHasher`, deterministic `Rng`, `Clock`, pure `Expr` with
  `VarLookup`, unified `vn_core::Error`. Std-only, zero dependencies,
  `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`.
- `vn-state`: `GameState` (variables `BTreeMap<Id,Value>`, clock, RNG,
  scene/anchor `Option<Id>`, typed accessors distinguishing missing vs
  wrong type, checked `add_int`, `state_hash()`), `PersistentProfile`
  (never rolled back), `Rollback` ring buffer, snapshot DTOs.
- `vn-story` and `vn-save` exist but `vn-actor` must **not** depend on
  them. Dependency direction is downward only.

Architecture laws:

- Headless and deterministic: no rendering, no file IO, no wall clock,
  no randomness except through `GameState`'s RNG if truly needed
  (actor logic should need none).
- No general event bus. Operations are explicit calls returning typed
  results/outcomes; presentation cues are the runtime's job later.
- Content is data: definitions reference everything by `vn_core::Id`
  (name text keys for i18n, asset IDs for media). No asset paths, no
  display strings, no `String` keys in the public API.
- Errors are typed enums with context. No `String` errors, no panics on
  hostile content or hostile state, no silent failure or silent
  correction. Clamping is allowed only where specified below and must
  be reported in the outcome.
- Weak Android target (3 GB RAM): plain data, `BTreeMap`/`Vec`, no
  `Rc`/`RefCell`, `Send` types, bounded sizes with explicit caps.

## What `vn-actor` is

The character sub-engine: who the actors are (immutable content
definitions), what they currently wear/look like/where they are, and
their numeric stats/relationships — with all live values stored in
`vn_state::GameState` variables so that save, rollback, story
conditions (`Expr` over variables), and state hashing work without any
new persistence machinery.

That last point is the central design decision of this brief: **actor
live state lives in `GameState` variables, addressed by explicit
variable IDs declared in the definitions.** The content compiler (later,
`vn-tools`) assigns stable variable IDs per actor field/stat; this
crate validates uniqueness and types. If you believe a separate
`ActorBook` with its own snapshot is better, argue it in `REPORT.md`
with the save/rollback/expr consequences spelled out — but the default
to beat is variables-in-`GameState`.

## Required design

### Definitions (immutable content)

- `ActorCatalog`: the validated, immutable set of actor definitions,
  built through a builder or constructor that validates everything
  below and computes a deterministic `content_hash()` (domain-separated
  via `vn_core::StateHasher`, canonical ordering, formatting-independent
  by construction since definitions are data, not text).
- `ActorDef`: `id: Id`, `name_key: Id` (i18n text key),
  `outfit_var: Id`, `pose_var: Id`, `location_var: Option<Id>`,
  `default_outfit: Id`, `default_pose: Id`,
  `default_location: Option<Id>`, `outfits: Vec<OutfitDef>`,
  `poses: Vec<PoseDef>`, `stats: Vec<StatDef>`.
- `OutfitDef`: `id: Id`, `layers: Vec<LayerDef>` where
  `LayerDef { slot: Id, asset: Id, z: i32 }`. Layers are the paper-doll
  stack (body, clothes, hair, accessories); resolution returns them in
  deterministic draw order.
- `PoseDef`: `id: Id`, `asset: Id` (base sprite/pose asset), plus an
  optional expression asset if you argue it belongs here rather than as
  a layer slot. Keep it minimal.
- `StatDef`: `id: Id`, `var: Id`, `min: i64`, `max: i64`,
  `default: i64`. Stats cover affection, energy, skills, relationship
  values — generic bounded integers. No float stats in v1; argue if
  wrong.

### Validation (catalog build time, all typed errors)

- No `Id::INVALID` anywhere; duplicate actor IDs rejected; duplicate
  outfit/pose/stat IDs within an actor rejected.
- Every declared variable ID (`outfit_var`, `pose_var`, `location_var`,
  each stat `var`) is unique across the **whole catalog** — two fields
  or stats sharing one variable is a content bug, rejected at build.
- `default_outfit`/`default_pose` must exist in that actor's lists;
  `default_location` consistency with `location_var` presence.
- Outfit layer slots unique within an outfit; layer count capped
  (doll layer cap from design: 6 merged layers is the render target —
  cap definition layers at a documented bound, argue the number).
- Stat `min <= default <= max`, `min <= max`, range width checked
  against overflow.
- Catalog size caps: actors, outfits per actor, poses per actor, stats
  per actor — documented constants, hostile content rejected, not
  truncated.
- Empty catalog: decide and document (probably valid; a game with no
  actors is degenerate but not corrupt).

### Live state operations (over `&mut GameState` / `&GameState`)

Stored representation: outfit/pose/location variables hold
`Value::Int(raw_id)`; absent variable means "not initialized";
`Value::Null` location means "nowhere" if you support it — decide,
document, test. Stats hold `Value::Int` within `[min, max]`.

- `initialize_actor(state, actor)` / `initialize_all(state)`: write
  defaults **only for missing variables**; existing values are
  validated (type, known outfit/pose, stat in range) and invalid
  existing values are typed errors, never overwritten silently.
  Idempotent on a healthy state.
- `set_outfit`, `set_pose`, `set_location` (location ID is opaque to
  this crate — `vn-world` owns location definitions; validate only
  nonzero/`None` handling), each returning the previous value or an
  outcome struct. Unknown actor/outfit/pose = typed error, state
  unchanged.
- `get_outfit`/`get_pose`/`get_location`: missing variable is a typed
  "not initialized" error, distinct from wrong-type and unknown-ID
  errors. Do not auto-initialize on read.
- `set_stat(state, actor, stat, value)` and
  `add_stat(state, actor, stat, delta)`: checked arithmetic, result
  clamped to `[min, max]`, outcome reports `before`, `after`, and
  whether clamping occurred. Overflow of `before + delta` must not
  panic; clamp from the checked result correctly at i64 extremes.
- `get_stat`: missing/wrong-type/out-of-range are distinct typed
  errors. Out-of-range stored values are corruption, not clamped on
  read.
- `resolve_appearance(state, actor) -> Appearance`: pure read returning
  actor ID, outfit ID, pose ID, pose asset, and layers in deterministic
  draw order (sort by `z`, tie-break by slot raw ID — or reject equal
  `z` at validation; decide and document). This is the bridge-facing
  output the UI/media layers will consume later; plain `Send` data,
  IDs only.
- `validate_state(state) -> Result<(), ActorError>` or a report type:
  check every actor's variables present-or-absent consistently, typed,
  known, in range. Decide fail-fast vs collect-all and document;
  a collect-all report is more useful for tools, fail-fast is simpler.
  Argue your choice.
- `referenced_vars()`: every variable ID the catalog reads/writes, for
  the future validator and save tooling.

### Errors

One `ActorError` enum (plus a catalog-build error type if separation is
cleaner), variants carrying the actor/field/stat IDs involved. Wrap
`vn_core::Error` where state access produces it; do not flatten context
away. Implement `Display` and `std::error::Error`.

## Out of scope

Rendering, asset loading, i18n text resolution, dialogue, schedules and
location definitions (`vn-world`), inventory/currency (`vn-sim`),
host-command registration (`vn-runtime`), serialization of definitions
(content format is `vn-tools` later), animation.

## Deliverable

A single crate `vn-actor` (edition 2021, depends only on `vn-core`,
`vn-state`, `std`), zipped **without `target/`**, containing `REPORT.md`
at the crate root with:

1. Arguments/deviations from this brief, with reasons.
2. The state-representation decision (variables-in-`GameState` vs
   alternative) and its save/rollback/expr consequences.
3. Exact verification commands and test counts (unit vs integration).
4. What is not covered.

Acceptance tests must include at least: catalog validation battery
(duplicates, invalid IDs, shared variable IDs, bad defaults, layer slot
duplicates, stat range violations, caps), initialize idempotence and
non-overwrite, set/get roundtrips, unknown actor/outfit/pose/stat
errors leaving state unchanged, stat clamp outcomes at both bounds and
i64-extreme deltas, appearance layer ordering determinism, content hash
stability across definition insertion order (or documented order
sensitivity with a test pinning it), hostile state battery (wrong
types, unknown stored IDs, out-of-range stats) returning typed errors
without panicking, and a save/rollback-relevant proof: actor changes
are visible in `GameState::state_hash()` and revert when the state is
restored from a snapshot/rollback checkpoint.

Verification bar: `cargo test` all passing, `cargo clippy --all-targets
-- -D warnings` clean, `cargo fmt --check` clean. Delete `target/`
before zipping; the workspace storage is limited.
