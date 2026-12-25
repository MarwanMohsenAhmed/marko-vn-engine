# `vn-actor` Implementation Report

## 1. Arguments & Deviations from the Brief

### 1.1 Removed `i64` stat range-width overflow rejection (Deviation)
- **Brief:** *"Stat `min <= default <= max`, `min <= max`, range width checked against overflow."*
- **Argument & Decision:** `vn-actor` validates `min <= max` and `min <= default <= max`, but **does not reject** ranges where `max - min` exceeds `i64::MAX` (e.g., `i64::MIN..=i64::MAX` or `-100..=i64::MAX`).
- **Why:** Nowhere inside `vn-actor` is `max - min` computed as a signed `i64`:
  - `StatDef::span(&self) -> u64` uses `self.max.abs_diff(self.min)`, which is exact for every `min <= max` in `i64` (up to `u64::MAX`).
  - `add_stat` computes `i128::from(before) + i128::from(delta)` and clamps in `i128` before casting back to `i64`, so `i64::MAX + 1` and `i64::MIN - 1` never overflow or panic and accurately report `clamped: true`.
  - Rejecting wide ranges would needlessly forbid full-width signed integer counters while adding zero safety inside `vn-actor`.

### 1.2 Rejected duplicate layer `z`-indices at catalog build time (Design Choice)
- **Brief:** *"(sort by `z`, tie-break by slot raw ID — or reject equal `z` at validation; decide and document)."*
- **Decision:** Reject duplicate `z` values within the same `OutfitDef` (`CatalogError::DuplicateLayerZ`) and pre-sort layers in strictly ascending `z` order at catalog build time.
- **Why:** `Id` values are assigned sequentially by `Interner` in insertion order. Tie-breaking draw order by `slot.raw()` would make visual stacking depend on string interning order across builds, and would silently mask authoring mistakes where multiple layers default to `z = 0`. With at most `MAX_LAYERS_PER_OUTFIT = 6` layers, distinct `z` values are trivial to author, guarantee interning-order-independent rendering, and allow `resolve_appearance` to emit layers without re-sorting on every call.

### 1.3 `MAX_LAYERS_PER_OUTFIT = 6` and other capacity caps (Design Choice)
- **Brief:** *"doll layer cap from design: 6 merged layers is the render target — cap definition layers at a documented bound, argue the number."*
- **Decision:**
  - `MAX_LAYERS_PER_OUTFIT = 6`
  - `MAX_ACTORS = 256`
  - `MAX_OUTFITS_PER_ACTOR = 128`
  - `MAX_POSES_PER_ACTOR = 128`
  - `MAX_STATS_PER_ACTOR = 64`
- **Why:** Setting `MAX_LAYERS_PER_OUTFIT = 6` enforces the 3 GB Android render budget directly at catalog construction time rather than allowing a looser definition bound (e.g., 16) to silently blow VRAM/compositing budgets at runtime. Offline compositing/merging belongs in `vn-tools`; the runtime catalog should only ever accept outfits that fit the target render stack. Outfits with `0` layers are permitted (base-pose-only sprites), and an empty catalog (`0` actors) is permitted as a valid degenerate case.

### 1.4 Kept `PoseDef` minimal without `expression_asset` (Design Choice)
- **Brief:** *"`PoseDef`: `id: Id`, `asset: Id` (base sprite/pose asset), plus an optional expression asset if you argue it belongs here rather than as a layer slot. Keep it minimal."*
- **Decision:** `PoseDef` contains only `{ id: Id, asset: Id }`.
- **Why:** Facial expressions vary orthogonally to body poses and outfits in visual novels. Folding an optional `expression_asset` into `PoseDef` either forces an `M × N` combinatorial explosion of poses or leaves expression untrackable as an independent variable. Pre-baked sprites already map 1:1 to `PoseDef::asset`, while paper-doll rigs can represent expressions as a layer slot (or a dedicated future `expression_var` if needed).

### 1.5 Atomic pre-flight validation in `initialize_actor` / `initialize_all` (Hardening)
- **Brief:** *"write defaults only for missing variables; existing values are validated ... invalid existing values are typed errors, never overwritten silently."*
- **Decision:** Both `initialize_actor` and `initialize_all` validate **all** existing target variables in a read-only planning pass before mutating `GameState`. On any error, zero variables are written. Both return `InitOutcome { variables_written }` (`0` on an already-initialized healthy state).

### 1.6 `set_*` requires initialized variables (Invariant Preservation)
- **Decision:** `set_outfit`, `set_pose`, `set_location`, `set_stat`, and `add_stat` all require the backing variable to already exist and hold a valid value in `GameState` before writing, returning `ActorError::NotInitialized` if absent (or the relevant corruption error if malformed).
- **Why:** This preserves the `validate_state` invariant ("an actor's variables are either all present or all absent") inductively across every `vn-actor` mutation: actors can only be brought into `GameState` atomically via `initialize_actor` / `initialize_all`, and `set_stat` / `add_stat` share one uniform `StatChange { before: i64, after: i64, clamped: bool }` outcome without `Option<i64>` ambiguity.

### 1.7 Location `"nowhere"` represented as `Value::Null` (Design Choice)
- **Decision:** When `location_var` is `Some(var)`, `Value::Null` represents `"nowhere"` (initialized, off-stage), cleanly distinct from a missing key (`NotInitialized`) and from `Value::Int(raw_id)` (placed at an opaque `vn-world` location). Actors with `location_var: None` are non-spatial and return `ActorError::LocationNotTracked` on location operations. `Value::Null` also works natively with `vn_core::Expr` (`actor_location == null`).

### 1.8 Collect-all `validate_state` and split `CatalogError` / `ActorError` (Design Choice)
- **Decision:** `validate_state` returns a `StateValidationReport` collecting every issue across all actors in deterministic ascending actor/field order (reporting `PartiallyInitialized` **and** still validating all present variables so corruption is never masked behind missing keys). Build-time errors (`CatalogError`) are separated from runtime errors (`ActorError`), and `ActorError::StateError` wraps `vn_core::Error` via `std::error::Error::source()`.

### 1.9 No float stats in v1 (Agreed with Brief)
- Integer stats (`i64`) with fixed-point scaling avoid IEEE-754 accumulation drift across repeated `add_stat` calls and keep replay determinism trivial; `vn_core::Value::expr_eq` / `expr_cmp` already handle exact `Int` vs `Float` comparisons in expressions.

---

## 2. State-Representation Decision: Variables in `GameState` vs `ActorBook`

**Decision: Keep actor live state in `vn_state::GameState` variables** (addressed by catalog-validated unique `Id`s), rather than introducing a separate `ActorBook` struct.

| Dimension | Variables in `GameState` (Chosen) | Separate `ActorBook` (Rejected) |
| :--- | :--- | :--- |
| **Save (`vn-save` / snapshots)** | `GameStateSnapshot` already exports/imports all `variables: BTreeMap<Id, Value>`. Zero new DTOs or save-format coupling. | Requires a new `ActorBookSnapshot` DTO, versioned save-file section, and coordinated load/validation in `vn-save`. |
| **Rollback (`vn_state::Rollback`)** | Atomic by construction: `Rollback::checkpoint` / `undo` / `redo` swaps `GameState` in one step, reverting outfit, pose, location, and stats alongside clock, RNG, and story position. | Requires a second rollback ring buffer or coupling `vn-state` upward to `vn-actor` (violating downward-only dependencies), risking undo/redo desync. |
| **Expressions (`vn_core::Expr`)** | Zero-adapter evaluation: `GameState` implements `VarLookup`, so story conditions (`sara_affection >= 50 && sara_location == null`) read actor state directly. | Requires a composite `VarLookup` adapter bridging `GameState` + `ActorBook` and defining precedence rules. |
| **State hashing** | Every actor mutation immediately reflects in `GameState::state_hash()`. | Requires hashing `ActorBook` separately and combining hashes in the runtime. |

**Mitigated trade-offs of variables-in-`GameState`:**
1. *Dynamic typing in `GameState`*: External scripts or corrupted saves can write wrong types, out-of-range stats, or invalid IDs (`<= 0` or `> u32::MAX`) into actor variables. `vn-actor` strictly validates every read/write without truncating casts (`u32::try_from` + `Id::from_raw`) and exposes `validate_state()`.
2. *Cross-subsystem variable ID collisions*: `ActorCatalog` enforces catalog-wide uniqueness across all actor fields and stats at build time and exposes `referenced_vars() -> &[Id]` so `vn-tools` / runtime validators can verify disjointness against story, world, and economy variables.

---

## 3. Exact Verification Commands & Test Counts

All commands were run inside `vn-actor/` with `rustc 1.100.1` / `cargo 1.100.1`:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

- **Unit tests (`src/`):** `6 passed; 0 failed; 0 ignored`
- **Integration tests (`tests/acceptance_and_hostile.rs`):** `12 passed; 0 failed; 0 ignored`
- **Doc-tests:** `0 passed; 0 failed; 0 ignored`
- **Total:** `18 passed; 0 failed`
- **`cargo clippy --all-targets -- -D warnings`:** clean (0 warnings)
- **`cargo fmt --check`:** clean

---

## 4. What Is Not Covered

Per the brief's out-of-scope boundary and v1 design:
- Rendering, compositing, image/asset loading, and animation state machines.
- Localization/i18n text resolution for `ActorDef::name_key`.
- Location definitions, travel graphs, and actor schedules (`vn-world`); location IDs are validated only as non-zero `Id`s or `None` (`Value::Null`).
- Inventory, equipment effects, and currency (`vn-sim`).
- Host-command registration (`vn-runtime`) and content file serialization/deserialization (`vn-tools`).
- Float stats and independent expression variables (deferred beyond v1).
- Cross-subsystem variable-ID collision checks between `vn-actor` and `vn-story`/`vn-world`/`vn-sim` (enabled via `ActorCatalog::referenced_vars()`, enforced by `vn-tools` / runtime).
