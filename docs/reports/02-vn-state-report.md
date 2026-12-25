# vn-state Implementation Report (Library 2)

## 1. Critique of the Brief & Deviations Implemented

No fundamental blockers were found in the brief or in `vn-core`. `vn-core` was left completely unmodified and is referenced by path (`vn-core = { path = "../vn-core" }`).

Where the brief left design points open to argument or contained subtle inconsistencies, the following decisions and deviations were made:

### Deviation 1: Fallible `set` / mutation methods rejecting `Id::INVALID`
- **Guide sketch**: Listed `set(Id, Value)` as infallible while requiring hostile snapshot import to reject `Id(0)`.
- **Problem**: `vn_core::Id` is a `u32` newtype with a public `Id::INVALID` (`0`) constant, not a `NonZeroU32`. If live state mutations accepted `Id::INVALID`, a valid in-memory `GameState` or `PersistentProfile` could export a snapshot containing ID `0` that fails to re-import, breaking the export-to-import roundtrip invariant.
- **Implementation**: `GameState::set`, `set_scene`, `set_anchor`, `set_position`, `from_parts`, and `PersistentProfile::mark_seen`, `unlock_achievement`, `set`, `from_parts` all return `vn_core::Result` and reject `Id::INVALID` with `Error::InvalidArgument`. `set_position` validates both IDs before mutating either so failed updates are atomic.

### Deviation 2: `Option<Id>` for `scene` and `anchor` (vs. reserved `Id::INVALID`)
- **Argument**: Storing `Option<Id>` with `Id::INVALID` forbidden inside `Some(...)` makes the unset state explicit in Rust's type system (`None`) instead of relying on callers to remember `.is_valid()` checks. In `GameStateSnapshot`, `0` maps cleanly to `None` and any non-zero `u32` maps to `Some(Id)`. `scene` and `anchor` remain independent so global-anchor games without scenes are supported.

### Deviation 3: Added `get_float` and symmetric `PersistentProfile` helpers + `VarLookup`
- **Guide sketch**: Listed `get_int`, `get_bool`, `get_str`, and `add_int` on `GameState`.
- **Implementation**: Added `get_float` alongside `get_int`/`get_bool`/`get_str` so all four non-null `Value` variants have symmetric typed accessors with distinct `Error::UnknownVariable` vs. `Error::TypeMismatch` errors. Provided the same typed helpers and `VarLookup` implementation on `PersistentProfile` so `vn-core` expressions can also query persistent variables when needed.

### Deviation 4: Reusing `vn_core::Error` and `vn_core::Result`
- **Argument**: Every fallible condition in `vn-state` (`UnknownVariable`, `TypeMismatch`, `IntegerOverflow`, `InvalidArgument`) already exists in `vn_core::Error`. Reusing it directly avoids wrapper boilerplate and lets downstream crates compose `Expr::eval(&state)?`, `state.add_int(...)?`, `state.clock_mut().advance(...)?`, and `GameState::from_snapshot(...)?` under one error type.

### Design Agreements & Cost Models
- **Module split**: Kept the suggested four modules (`state`, `profile`, `rollback`, `snapshot`), re-exported cleanly from `src/lib.rs` with `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]`.
- **Variables map (`BTreeMap<Id, Value>`)**: Kept `BTreeMap` over a sorted `Vec<(Id, Value)>`. Both give deterministic ascending `Id` iteration with zero hash-randomization risk; `BTreeMap` avoids $O(n)$ shifts on inserts/removals when dynamic flag counts grow into the thousands, while remaining `std`-only.
- **`GameState` does not own `Interner`**: Agreed. `Interner` is monotonic content metadata shared across runs and checkpoints; embedding it in `GameState` would force every rollback checkpoint to clone the entire string table.
- **`add_int` on missing variable**: Agreed with the guide — returns `Err(Error::UnknownVariable { id })` rather than silently treating missing keys as `0`, matching `vn_core::VarLookup` and surfacing typos early. Checked arithmetic returns `Err(Error::IntegerOverflow)` without mutating the stored value.
- **`PersistentProfile` counters**: Included `completed_playthroughs: u32` with checked `record_completed_playthrough(&mut self) -> Result<u32>`. Agreed with excluding wall-clock play time: wall-clock minutes are non-deterministic platform telemetry and do not belong in hashed simulation state.
- **`Rollback` contract, zero-clone swaps, and 3 GB Android cost model**:
  - Callers invoke `checkpoint(&state)` **before** applying a player step/choice mutation. `undo(&mut state)` and `redo(&mut state)` swap states in place using `std::mem::replace` (zero allocations on undo/redo; cloning occurs only on `checkpoint`).
  - Strict memory invariant: `undo_len() + redo_len() <= capacity()` at all times.
  - **Clone cost model on Android 10 (3 GB RAM)**: `GameState` fixed overhead is ~80 bytes. Each `BTreeMap<Id, Value>` entry uses ~55–60 bytes including B-tree node slack (since `Value` is 32 bytes), plus heap bytes for `Value::Str`. At typical VN scale (500 variables, ~20% short strings), one snapshot is ~35–40 KiB (~400 KiB at default capacity 10; ~2.5 MiB at max capacity 64, <0.1% of 3 GB RAM). Even at heavy management-sim scale (5,000 variables), capacity 10 is ~4 MiB and cloning takes well under 1 ms at choice boundaries. Structural sharing (persistent HAMT/B-tree) would add `Arc` atomic refcount overhead to every read/write and significant complexity without std support — not justified in v1 before profiling real content.
- **Snapshot import validation (unsorted vs. duplicates)**: Export always emits canonically sorted `Vec`s (ascending raw `u32` ID). Import accepts unsorted entries and normalizes them into `BTreeMap`/`BTreeSet` (convenient for unordered formats like JSON objects in `vn-save`), while strictly rejecting duplicate IDs, invalid ID `0`, and all-zero RNG state `[0, 0, 0, 0]`.
- **Deterministic hashing**: `GameState::state_hash()` and `PersistentProfile::profile_hash()` use `vn_core::StateHasher` with distinct domain-separation tags (`"vn-state:GameState:v1"`, `"vn-state:PersistentProfile:v1"`) and `u64` length prefixes (never `usize`) for every collection so hashes are identical across 32-bit Android and 64-bit Windows/Android and immune to cross-field boundary collisions.

## 2. Verification Commands & Exact Test Counts

All commands were run inside `vn-state/` with `vn-core/` as an unmodified sibling directory:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Exact test counts (all green, 0 warnings):
- **Unit tests (`src/lib.rs`)**: 11 passed, 0 failed, 0 ignored
- **Integration tests (`tests/acceptance_and_hostile.rs`)**: 9 passed, 0 failed, 0 ignored
- **Doc-tests**: 0 passed, 0 failed, 0 ignored
- **Total**: **20 passed, 0 failed, 0 ignored**

## 3. Deliberately Not Covered (Out of Scope)

Per the brief, the following are intentionally excluded from `vn-state`:
- Serialization formats (`serde`, JSON, CBOR, binary codecs — owned by `vn-save`)
- File I/O or save-slot management
- Story/scene/anchor execution logic (`vn-story`)
- Economy, inventory, or calendar simulation rules (`vn-sim`)
- Achievement evaluation rules (`vn-runtime`; `PersistentProfile` stores earned IDs only)
- UI, async runtimes, threading, event bus, and snapshot diffing/compression
