# Phase 5 — `vn-runtime` Builder Implementation Report

## 1. Scope & Files Changed

Phase 5 only (`crates/vn-runtime`, plus a 3-arm exhaustive `EngineEvent` match update in `crates/vn-tools/src/play.rs`; zero third-party dependencies in `vn-runtime`, `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`):

- `crates/vn-runtime/src/config.rs` — Added `DEFAULT_BACKLOG_CAPACITY` (`100`), `MAX_BACKLOG_CAPACITY` (`1_000`), `LoadPolicy::{Strict, PatchCompatible}`, and `EngineConfig::{load_policy, backlog_capacity, minigame_max_duration_ms}` with bounds validation.
- `crates/vn-runtime/src/error.rs` — Added `ConditionOwner::Story`, `StartupIssue::StoryWritesOwnedVar { var, owner }`, and `MinigameBudgetKind::MaxDurationMs` with `Display` formatting.
- `crates/vn-runtime/src/types.rs` — Added `BacklogEntry`, `EngineCommand::Tick { dt_ms }`, and `EngineEvent::{ClueDiscovered, CraftCompleted, ProgramPatched}`.
- `crates/vn-runtime/src/minigame.rs` — Added `MinigameSpec { max_duration_ms, max_work_units_per_step, max_steps }`, defaulted `MinigameFactory::spec(&self) -> MinigameSpec`, `MinigameRegistry::spec(id)`, and updated `MinigameRegistry::create` to return `(Box<dyn MinigameSession>, MinigameSpec)`.
- `crates/vn-runtime/src/host.rs` — Added `ArgKind::Named`, `Value::Id` support in `ArgKind::{Id, OptionalId}` and `builtin::{require_id, require_optional_id}`, defaulted `HostHandler::execute_named`, `FnNamedHostHandler`, `HostRegistry::{register_named_fn, register_std_builtins, with_std_builtins, dispatch_named}`, and `pub mod std_builtin` implementing all 13 canonical `std.*` named-arg builtins plus `auto_register_interned`.
- `crates/vn-runtime/src/rollback.rs` — Extended `StoryCheckpoint` and `PairedRollback::{commit_checkpoint, undo, redo}` to snapshot and restore the `VecDeque<BacklogEntry>` dialogue ring alongside `GameState` and `StoryMachine`.
- `crates/vn-runtime/src/engine.rs` — Implemented all 7 Phase 5 behaviors: `std.*` auto-registration, owned-var write protection + read typo hole fix (`written_vars` vs `read_vars`), stale menu refresh after management steps, `StageState` tracking (`Engine::stage()`) + deterministic restore cues on `Undo`/`Redo`/`Load`, `LoadPolicy` + `ProgramPatched`, `FrameKind::MinigameRequest` auto-entry + `EngineCommand::Tick { dt_ms }` + `MinigameSpec` duration/step/work-unit enforcement, dialogue backlog ring (`Engine::backlog()`, `Engine::backlog_len()`), and full transactional `restore_pre_step`.
- `crates/vn-runtime/src/lib.rs` — Re-exported `LoadPolicy`, `DEFAULT_BACKLOG_CAPACITY`, `MAX_BACKLOG_CAPACITY`, `MinigameSpec`, and `BacklogEntry`; updated crate documentation.
- `crates/vn-tools/src/play.rs` — Added match arms for `EngineEvent::{ClueDiscovered, CraftCompleted, ProgramPatched}` in `event_kind_name` so the workspace compiles cleanly.
- `crates/vn-runtime/tests/runtime_suite.rs` — Updated `p0_3_runtime_menu_choice_honors_rendered_snapshot_after_management_command` to assert the Phase 5 stale-menu refresh behavior.
- `crates/vn-runtime/tests/phase5_runtime_and_hostile.rs` — Added 9 acceptance and hostile tests covering all 7 Phase 5 requirements and transactional rollback invariants.
- `docs/reports/phase5-vn-runtime-report.md` — This report.

## 2. Implemented Changes

1. **Owned-Var Write Protection & Read Typo Hole Fix (`crates/vn-runtime/src/engine.rs`, `error.rs`)**
   - Startup validation rejects any story `Set`/`AddVar` targeting a variable owned by `ActorCatalog`, `WorldCatalog`, or `SimCatalog` via `StartupIssue::StoryWritesOwnedVar { var, owner }`.
   - Built `known_vars` strictly from `owned_vars ∪ program.written_vars() ∪ external_vars` (replacing `program.referenced_vars()` so read-only typos are never promoted into known variables) and validated `program.read_vars()` against `known_vars` (`ConditionOwner::Story`). Reading catalog-owned variables in story expressions remains permitted.

2. **Stale Menu Refresh After Management Steps (`crates/vn-runtime/src/engine.rs`)**
   - After a management command mutates `GameState` (plus triggers/achievements) while resting on `FrameKind::Menu`, `exec_management_step` refreshes `current_frame` via `StoryMachine::reconstruct_frame(&self.state)` and updates the rendered menu snapshot.
   - If reconstruction fails (for example `StoryError::NoVisibleOptions`), the entire management step is rolled back transactionally.

3. **`StageState` Tracking & Deterministic Restore Cues (`crates/vn-runtime/src/engine.rs`)**
   - Exposed `Engine::stage(&self) -> &StageState` tracking live background, actor sprites, and audio channels.
   - `Undo`, `Redo`, and `Load` diff the prior and restored `StageState` and emit deterministic presentation restore cues (`HideAll` when clearing previous actors, `Background`, `Show` per actor in ascending `Id` order, `StopAudio` for stopped channels, and `Audio` for active channels).

4. **All 13 `std.*` Multi-Arg Builtins & Cap Enforcement (`crates/vn-runtime/src/host.rs`, `engine.rs`, `types.rs`)**
   - Implemented named-arg `std.*` handlers (`std.add_currency`, `std.remove_currency`, `std.add_item`, `std.remove_item`, `std.craft`, `std.add_stat`, `std.set_stat`, `std.set_outfit`, `std.set_pose`, `std.advance_quest`, `std.discover_clue`, `std.advance_time`, `std.advance_day`) with auto-registration of interned `std.*` symbols in `Engine::construct`.
   - Enforced sub-engine invariants (`max_balance`, `max_stack`, stat clamping, quest stage transitions, clock bounds) and rejected missing, unknown, or wrong-typed arguments transactionally.

5. **`LoadPolicy` (`Strict` / `PatchCompatible`) & `ProgramPatched` Event (`crates/vn-runtime/src/config.rs`, `engine.rs`, `types.rs`)**
   - `EngineConfig::load_policy` switches between `StoryMachine::from_snapshot_with_limits` (`Strict`, default) and `StoryMachine::from_snapshot_compatible_with_limits` (`PatchCompatible`).
   - Under `PatchCompatible`, loading a save whose `content_hash` differs from the live `Program` emits `EngineEvent::ProgramPatched { program, saved_hash, current_hash }` while still rejecting deleted current/return nodes transactionally.

6. **`MinigameRequest` Mode, `Tick { dt_ms }`, & `MinigameSpec` Max Duration Abort (`crates/vn-runtime/src/minigame.rs`, `engine.rs`, `config.rs`, `error.rs`, `types.rs`)**
   - Hitting `FrameKind::MinigameRequest` during `exec_story_step` automatically instantiates the registered minigame and enters `Mode::Minigame(id)` transactionally (rolling back the entire step if unregistered or creation fails).
   - Added `EngineCommand::Tick { dt_ms: u32 }` for advancing active minigames (rejected as `IllegalInMode` outside `Mode::Minigame`).
   - Enforced strictest-wins caps across `MinigameSpec` and `EngineConfig` (`max_duration_ms`, `max_work_units_per_step`, `max_steps`), aborting cleanly to pre-entry state (`GameState`, `StoryMachine`, `backlog`, `Mode::Story`) on breach with `MinigameBudgetKind::MaxDurationMs`.

7. **Dialogue Backlog Ring & Rollback Synchronization (`crates/vn-runtime/src/types.rs`, `rollback.rs`, `engine.rs`, `config.rs`)**
   - Added bounded `VecDeque<BacklogEntry>` ring (`DEFAULT_BACKLOG_CAPACITY = 100`, `MAX_BACKLOG_CAPACITY = 1_000`) recording committed `FrameKind::Say` frames.
   - Synchronized backlog snapshots inside `PairedRollback` for `Undo`/`Redo`, restored on transactional step errors and minigame abort, and cleared on `Load`/`NewGame`.

## 3. Verification Commands & Exact Test Counts

- `cargo fmt --all -- --check` — **PASS** (0 diffs)
- `cargo clippy --workspace --all-targets -- -D warnings` — **PASS** (0 warnings)
- `cargo test --workspace` — **PASS** (**257 passed, 0 failed** across all 13 crates):
  - `vn-runtime`: **35 passed, 0 failed** (9 `minigame_and_save` + 9 `phase5_runtime_and_hostile` + 17 `runtime_suite`)
  - `vn-actor`: 19 passed (6 unit + 13 integration)
  - `vn-core`: 38 passed (28 unit + 10 integration)
  - `vn-gpu`: 1 passed
  - `vn-i18n`: 5 passed
  - `vn-media`: 3 passed
  - `vn-save`: 22 passed (4 unit + 13 `acceptance_and_hostile` + 5 `phase4_v2_and_hostile`)
  - `vn-sim`: 22 passed (2 unit + 20 integration)
  - `vn-state`: 25 passed (13 unit + 12 integration)
  - `vn-story`: 30 passed (7 unit + 23 integration)
  - `vn-tools`: 17 passed
  - `vn-ui`: 14 passed (8 unit + 6 `phase8_hostile`)
  - `vn-world`: 26 passed (6 unit + 20 integration)
- Arabic `.rs` scan (`crates/vn-runtime/**/*.rs`, `crates/vn-tools/src/play.rs`) — **PASS** (**0** Arabic codepoints)
- Library panic/unwrap scan (`crates/vn-runtime/src/**/*.rs`) — **PASS** (**0** hits)
- Dependencies in `crates/vn-runtime/Cargo.toml` — **0** third-party crates (workspace crates `vn-core`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim` only)
