# Neon brief — Library 2: vn-state (Marko VN Engine)

You are Neon, building one library of a visual-novel / management-simulation
engine, library by library. This brief is self-contained. First argue with
the guide: if part of it is wrong, say so in your report and implement the
corrected version, flagging every deviation. If you find a fundamental
blocker, stop and report instead of building the wrong thing.

## Context

- Library 1, `vn-core`, is done and verified (32 tests). Its source is
  attached as `vn-core.zip` because `vn-state` depends on it for real.
  Unzip it as a sibling directory and depend on it by path:
  `vn-core = { path = "../vn-core" }`. Do not modify vn-core; if you believe
  it must change, say so in your report instead of changing it.
- Deterministic simulation: same inputs + same seed = same state hash on
  Android and Windows, headless included.
- Weak Android target: Android 10 / API 29, 3 GB RAM.
- No event bus anywhere in this engine.
- Why this library exists: if every sub-engine owned its own mutable state,
  atomic rollback across story/time/place/clothes/money would be impossible.
  `vn-state` is the one unified serializable state; sub-engines work over it
  as near-pure functions.

## vn-core API you build on (exact, do not guess)

- `Value`: `Null`, `Bool(bool)`, `Int(i64)`, `Float(FiniteF64)`,
  `Str(String)`; `Value::float(f64) -> Result<Value>` rejects NaN/Inf and
  normalizes -0.0. Strict `PartialEq`/`Eq`. `Value::state_hash() -> u64`.
- `StateHasher`: `write_bytes/write_u8/write_u32/write_u64/write_i64/
  write_str/write_value`, platform-independent.
- `Id(u32)`: `Id::from_raw(u32) -> Option<Id>` (0 invalid), `raw()`,
  `is_valid()`, `Ord`. `Interner`: `intern/get/resolve/len/entries/
  from_entries` (rejects duplicates).
- `Rng`: `from_seed(u64)`, `from_state([u64;4]) -> Result` (rejects all-zero),
  `state() -> [u64;4]`, `next_u64/next_range/next_range_inclusive/
  next_bool/chance_permille`.
- `Clock`: `new()`, `from_total_minutes(u64)`, `total_minutes()`,
  `advance(u64) -> Result`, `day()/minute_of_day()/hour()/minute()`.
- `Expr::parse(source, &mut Interner)`, `eval(&vars)`, `eval_bool(&vars)`,
  `referenced_vars() -> Vec<Id>`; trait
  `VarLookup { fn get(&self, id: Id) -> Option<&Value> }`.
- `Error` enum + `Result<T>`; includes `InvalidArgument { message }`,
  `TypeMismatch`, `IntegerOverflow`, `UnknownVariable`, `LimitExceeded`.

## Deliverable

A single Rust crate named `vn-state` (edition 2021), depending only on
`vn-core` by path, otherwise std-only:

- `src/lib.rs` re-exporting the public API, documented. Suggested modules:
  `state`, `profile`, `rollback`, `snapshot` (argue if you split otherwise).
- `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`.
- Extensive tests. `REPORT.md` with your argument, deviations, exact test
  counts and commands, and what is deliberately not covered.
- Return `vn-state.zip` only (not vn-core), no `target/`.
- No Arabic in code identifiers/strings. English only.
- Must pass `cargo test`, `cargo clippy --all-targets -- -D warnings`,
  `cargo fmt --check`.

## Spec

### GameState (one run)
- Variables: map `Id -> Value` with deterministic iteration order
  (guide: `BTreeMap`; argue if you prefer another structure, but iteration
  and hashing must never depend on hash randomization).
- `clock: Clock`, `rng: Rng`.
- Story position: `scene: Id`, `anchor: Id` — stable IDs only, never line
  numbers/offsets, so content patches cannot corrupt saves. Both start
  invalid/unset in a documented way (argue: `Option<Id>` vs reserved Id).
- GameState does NOT own the `Interner`; content owns names, state holds
  IDs only. (Argue if you disagree.)
- Construction: `GameState::new(seed: u64)` and a builder/from-parts path
  for save loading with validation.
- Variable access: `get(Id) -> Option<&Value>`, `set(Id, Value)`,
  `remove(Id)`, `contains(Id)`, deterministic `iter()`.
  Typed helpers with honest errors (missing vs wrong type are different
  errors): `get_int`, `get_bool`, `get_str`, and checked
  `add_int(Id, delta) -> Result<i64>` (missing variable: argue error vs
  treat-as-zero; guide leans error — silent zero hides content bugs).
- Implements `VarLookup` so `Expr::eval(&state)` works directly.
- `state_hash() -> u64` via `StateHasher` covering variables in Id order,
  clock minutes, RNG state, scene and anchor. Same state, same hash, every
  platform; any field change changes the hash (test sensitivity per field).

### PersistentProfile (across runs, never rolled back)
- Seen anchors: set of `Id` (skip/read tracking), achievements: set of
  `Id`, persistent variables: `Id -> Value` map, plus counters you argue
  for (guide: completed playthroughs `u32`; total play minutes belong to
  the platform/wall clock, not here — argue if you disagree).
- Deliberate invariant, document it loudly: rollback never touches the
  profile. Seen/achievements are monotonic facts; this is what prevents
  the spend-coin → achievement → rollback inconsistency.
- Same deterministic iteration + `profile_hash()`.

### Rollback
- Ring buffer of snapshots with configurable capacity (guide: default 10,
  valid 1..=64, invalid capacity is an error at construction).
- API shape to argue: a `Rollback` struct owning `VecDeque<GameState>`
  snapshots + redo stack, with `checkpoint(&state)`, `undo(&mut state) ->
  bool`, `redo(&mut state) -> bool`, `can_undo/can_redo`, `clear()`.
  A new checkpoint after undo clears the redo stack.
- Snapshot = full `GameState` clone (variables + clock + RNG + position),
  so undo is atomic by construction. Argue the clone cost honestly for a
  VN-scale variable count on 3 GB Android, and whether structural sharing
  is worth it in v1 (guide: no — measure first; but state the cost model).
- Eviction: oldest snapshot dropped at capacity; undo stops cleanly at the
  oldest retained snapshot.
- Profile is never inside snapshots.

### Snapshot DTO (for vn-save later; no serialization format here)
- Plain-data export/import of GameState and PersistentProfile using only
  primitives: variables as sorted `Vec<(u32, Value)>`, clock as `u64`
  minutes, RNG as `[u64; 4]`, scene/anchor as `u32` (0 = unset if you use
  Option), seen/achievements as sorted `Vec<u32>`.
- Import validates hostile/corrupt data and errors, never panics:
  duplicate variable IDs, Id 0 where invalid, all-zero RNG state,
  unsorted-or-duplicate set entries (argue reject vs normalize; guide:
  reject duplicates, accept any order by sorting — decide and document).
- Export→import roundtrip preserves `state_hash()`/`profile_hash()` exactly.

## Out of scope — do not build

Serialization formats (serde/JSON/CBOR — vn-save owns them), file I/O,
story/scene logic (vn-story), economy/inventory (vn-sim), achievements
rules/evaluation (vn-runtime; profile only stores earned IDs), UI, async,
threads, event bus, diffing/compression of snapshots.

## Acceptance

- All commands green; report exact test counts.
- Atomicity test: change variable + advance clock + draw RNG + move anchor,
  checkpoint/undo restores all four exactly, including the next RNG output
  repeating identically after undo.
- Redo cleared by a new checkpoint; ring eviction at capacity; undo at
  oldest snapshot returns false without corrupting state.
- Profile untouched by undo/redo (seen/achievement added between
  checkpoints survives rollback).
- Hash determinism: identical construction paths → identical hash;
  per-field sensitivity (variable value, variable type Int vs Float,
  clock, RNG state, scene, anchor).
- Hostile import tests: duplicates, zero IDs, zero RNG state — errors, no
  panics. Roundtrip hash preservation.
- Expression integration test: parse an expression with vn-core, evaluate
  it against GameState via VarLookup, change a variable, re-evaluate.
