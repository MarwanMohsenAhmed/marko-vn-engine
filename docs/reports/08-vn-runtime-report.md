# Library 8 — `vn-runtime` Implementation Report

## Overview

`vn-runtime` is the deterministic, headless orchestrator for the Marko VN Engine. It coordinates all seven verified engine crates (`vn-core`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim`) with zero third-party dependencies (`std` only), `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, edition 2021, and no general Event Bus.

## Deviations & Arguments Against the Brief

1. **Checkpoint commit timing (snapshot before step, commit only on success):**
   - *Brief:* Lists "1. Checkpoint: pair `Rollback::checkpoint(state)` with `StoryMachine::to_snapshot()`" before step 2.
   - *Argument & Implementation:* Pushing into `Rollback` before steps 2–5 execute would immediately clear `redo_stack` (per `vn-state` semantics). If steps 2–5 then fail, popping the checkpoint would still leave `redo_stack` destroyed, violating bit-identical rollback on failure. Instead, `Engine` captures lightweight pre-step snapshots (`pre_state`, `pre_story`, `pre_profile`, `pre_frame`) before step 2, executes steps 2–5, restores all four on any error (leaving `PairedRollback` and `redo_stack` completely untouched), and commits the checkpoint to `PairedRollback` only after steps 2–5 succeed.
2. **Profile rollback on failed steps (`seen_anchors` do not survive failure):**
   - *Brief:* Notes that seen-node marking is monotonic and "arguably survives" a failed step.
   - *Argument & Implementation:* If step 2 (`StoryMachine::advance`) marks node `N` seen in `PersistentProfile` and step 3 (host command) or step 4 (trigger) fails, the step is rolled back and the player never sees node `N`'s frame. Allowing `seen_anchors` to survive would cause skip-seen mode to treat an unrendered, rolled-back node as already read, and would also leak profile mutations made by earlier host handlers in the failed step. `Engine` snapshots `PersistentProfile` before each step and restores it atomically on failure.
3. **Strict condition-variable declaration retained (`external_vars` not weakened):**
   - *Brief:* Asks to argue if requiring every condition variable to be owned, story-referenced, or listed in `external_vars` is too strict for dynamic flags.
   - *Argument & Implementation:* In an interned-`Id` deterministic engine, an undeclared variable in a condition expression is overwhelmingly a typo that would otherwise fail mid-playthrough with `vn_core::Error::UnknownVariable`. Flags written by custom host handlers or minigames are still statically known `Id`s and belong in `external_vars`. Strict startup validation is retained.
4. **Additional startup checks beyond the brief:**
   - **Trigger command arity:** `vn_world::TriggerDef` emits only `command: Id` (no argument payload). Startup validation rejects trigger commands whose registered `HostHandler::arg_kind()` does not accept `None` (`ArgKind::None`, `ArgKind::OptionalId`, or `ArgKind::Any`).
   - **Actor default locations:** When `WorldCatalog` defines locations (`location_count() > 0`), any `ActorDef::default_location = Some(loc)` is verified to exist in `WorldCatalog`.
   - **Achievement rewards:** Every `Grant` in `AchievementDef::reward` is validated at startup against `SimCatalog` (valid non-zero ID, currency/item exists, positive amount/qty within `max_balance`/`max_stack`).
   - **Interner completeness:** Every `known_var` is checked via `interner.resolve(var)` at startup so `vn-save::serialize_run` cannot fail mid-game with `MissingVariableName`.
5. **Paired rollback includes resting `Option<Frame>`:**
   - `PairedRollback` pairs `vn_state::Rollback` with synchronized `(StorySnapshot, Option<Frame>)` undo/redo stacks so shells immediately receive the restored resting frame in `EngineOutput::frame` after `Undo`/`Redo` without needing an extra step.
6. **`StoryMachine`'s `FrameKind::Screen` vs `Mode::Screen(Id)`:**
   - `OpenScreen`/`CloseScreen` are explicit mode transitions. Resting on `vn-story`'s `FrameKind::Screen` remains in `Mode::Story` so `Continue` advances past it directly while shells may open a management screen overlay via `OpenScreen` if desired.

## Core Policies & Decisions

### Checkpoint Policy (`CheckpointPolicy`)
- **Default:** `CheckpointPolicy::AllMutatingSteps` — story advances, management actions (`Travel`, `Buy`, `Sell`, `Transact`, `Grant`, `RollLoot`, `Restock`, `AdvanceQuest`, `SetOutfit`, `SetPose`), and minigame entry/completion all record paired rollback checkpoints.
- **Alternative:** `CheckpointPolicy::StoryOnly` — only story steps and minigame boundaries checkpoint; management commands do not push rollback entries.
- **Rationale:** In a VN + management hybrid, management actions can fire triggers and alter story branches; making `AllMutatingSteps` the default ensures Undo reverses a misclicked purchase or travel instead of jumping past it into earlier dialogue. Non-mutating commands (`OpenScreen`, `CloseScreen`, `Save`) never push checkpoints.

### Atomicity & Profile-on-Failure Semantics
- Every mutating step snapshots `(GameState, StorySnapshot, PersistentProfile, Option<Frame>)` prior to execution.
- Any error in story advancement, management mutation, host dispatch, trigger evaluation/dispatch, or achievement evaluation restores all four bit-identically and leaves `PairedRollback` (including `redo_stack`) unchanged.
- Achievement unlock and reward grant execute together atomically: `sim.grant` runs before `profile.unlock_achievement`, and both roll back together if the step fails.

### Host Argument Encoding (`HostRegistry` & `host::builtin`)
- `ArgKind`: `None`, `Int`, `Float`, `Bool`, `Str`, `Id` (`Value::Int` in `1..=u32::MAX`), `OptionalId` (`None | Value::Null | valid Id`), `Any`.
- Because `vn_story::HostCommand.arg` is a single `Option<Value>` and `vn_world::TriggerDef` carries no arg, built-ins use **bound-target constructors**:
  - Parameterized story built-ins: `give_item(item)` / `remove_item(item)` (`Int`), `add_currency(cur)` / `remove_currency(cur)` (`Int`), `set_actor_stat(actor, stat)` / `add_actor_stat(actor, stat)` (`Int`), `set_outfit(actor)` / `set_pose(actor)` (`Id`), `set_actor_location(actor)` (`OptionalId`), `advance_quest(quest)` (`Id`), `travel()` (`Id`), `restock_shop()` (`Id`), `roll_loot()` (`Id`), `advance_clock()` (`Int`).
  - Trigger-compatible `ArgKind::None` fixed-arg variants: `*_fixed`, `advance_quest_to`, `travel_to`, `grant_bundle(grants)`.
- `HostContext` exposes read-only `Interner`, `ActorCatalog`, `WorldCatalog`, `SimCatalog`, `StepPhase`, and mutable `&mut GameState` + `&mut PersistentProfile`.
- Handlers are `Send` engine-side Rust code (trusted, never Game Pack data) and must be deterministic (no wall clock, no I/O, randomness only via `ctx.state_mut().rng_mut()`).

### Presence Precedence (`PresencePolicy`)
- **Default:** `PresencePolicy::PlacementWinsWhenSet` — explicit placement (`Some(loc)`) wins; `None` (`Value::Null`) or untracked actors fall through to `WorldCatalog::scheduled_location`.
- **Alternatives:** `PresencePolicy::PlacementWins` (`None` on an actor with `location_var` means explicitly offstage/nowhere, overriding schedule) and `PresencePolicy::ScheduleWins` (active schedule overrides placement).
- `effective_location(actor)` and `actors_present(location)` are pure queries returning `ActorPresence { actor, scheduled, placed, effective }` and never mutate `GameState`.

### Achievement Reward-Failure Policy (`AchievementRewardPolicy`)
- **Default:** `AchievementRewardPolicy::DeferOnRewardFailure` — if `sim.grant` fails with `SimError::InventoryFull` or `SimError::CurrencyCapExceeded`, the achievement is **not** unlocked, the player's step succeeds, `EngineEvent::AchievementRewardDeferred` is emitted, and the achievement retries automatically on subsequent steps until space is freed.
- **Alternative:** `AchievementRewardPolicy::FailStepOnRewardFailure` — rolls back the entire step on capacity failure.
- Unlocking without granting the reward is never permitted (earned rewards are never silently eaten). Already-unlocked achievements skip condition evaluation. `NewGame` preserves `PersistentProfile`.

### Minigame Contract, Budget, RNG Fork & Snapshot Policy
- **Entry & RNG fork:** `StartMinigame` records a pre-entry boundary `(GameState, StorySnapshot, Frame, PersistentProfile, Mode)` inside `ActiveMinigame` and forks a child `Rng` via `fork_rng(parent, minigame_id)`: draws one `u64` from `GameState::rng_mut()`, mixes with `minigame_id.raw() * 0x9E37_79B9_7F4A_7C15`, and initializes `Rng::from_seed`.
- **Budgets:** Cooperative per-step `work_units <= config.minigame_step_budget` (default `1_000`) and per-session `steps_taken <= config.minigame_max_steps` (default `100_000`). Exceeding either (or returning `MinigameError`) aborts the session and restores the pre-entry boundary bit-identically.
- **Outcome validation:** `MinigameOutcome { values, grants, host_commands }` is applied exclusively by `vn-runtime`. Every key in `values` must be in `known_vars` and **not** in `owned_vars` (preventing minigames from corrupting catalog invariants); `grants` apply via `vn-sim`, `host_commands` dispatch through `HostRegistry`, followed by triggers and achievements. On success, the pre-entry boundary is committed to `PairedRollback` so `Undo` reverts the entire minigame + outcome.
- **Save-during-minigame:** Explicitly rejected (`RuntimeError::IllegalInMode`) because `vn-save` v1 has no minigame-snapshot field; saving mid-minigame is never silently lossy. `Undo` during a minigame cleanly aborts to pre-entry.

### Save/Load Coordination & Interner Validation
- `AUTOSAVE_SLOT = 0`. `Save { slot }` writes both run (`GameState` + `StorySnapshot`) and `PersistentProfile` via `SaveStore` using strictly monotonic generations (`max(disk_next, last_mem + 1)`), making generation regression impossible by construction. Standalone `save_profile()` / `load_profile()` are also provided.
- `Load { slot }` deserializes into a **cloned trial `Interner`**:
  1. Rejects with `ForeignSaveVariable` if `trial_interner.len() > self.interner.len()`.
  2. Rejects with `UnknownSaveVariable` if any variable ID in loaded `GameState` is outside `known_vars`.
  3. Validates `StorySnapshot` against `Program` (`program` ID, `content_hash`, call stack depth & return nodes) and verifies `scene`/`anchor` consistency.
  4. Runs `validate_state` across `ActorCatalog`, `WorldCatalog`, and `SimCatalog`.
  5. Only after all checks pass: swaps state & machine atomically, resets mode to `Mode::Story`, clears `PairedRollback` (no undo across save loads), and surfaces `LoadSource` / `fell_back` in `EngineEvent::GameLoaded`. Any failure leaves the running game and `Interner` bit-identical.

## Explicit Caps & Constants

| Constant | Value | Purpose |
|---|---:|---|
| `DEFAULT_MAX_COMMANDS_PER_STEP` | `256` | Default max dispatched host + trigger + outcome commands per step |
| `MAX_COMMANDS_PER_STEP_CAP` | `4_096` | Upper ceiling for configurable `max_commands_per_step` |
| `DEFAULT_MINIGAME_STEP_BUDGET` | `1_000` | Default max cooperative work units per minigame input step |
| `DEFAULT_MINIGAME_MAX_STEPS` | `100_000` | Default max input steps per minigame session |
| `MAX_ACHIEVEMENTS` | `1_024` | Max achievement definitions per bundle |
| `MAX_HOST_HANDLERS` | `1_024` | Max registered host handlers in `HostRegistry` |
| `MAX_MINIGAMES` | `256` | Max registered minigame factories in `MinigameRegistry` |
| `AUTOSAVE_SLOT` | `0` | Conventional autosave slot index |

## Verification Commands & Counts

Executed in `vn-runtime/`:
- `cargo test` — **20 passed, 0 failed, 0 ignored** (`tests/runtime_suite.rs`: 14 passed; `tests/minigame_and_save.rs`: 6 passed)
- `cargo clippy --all-targets -- -D warnings` — **0 warnings, 0 errors**
- `cargo fmt --check` — **clean (exit 0)**

## What Is Not Covered (Out of Scope & Limitations)

- UI rendering, text shaping, media/asset loading, i18n string resolution, and platform JNI/FFI bindings (shells must wrap FFI boundaries in `std::panic::catch_unwind`).
- Definition file parsing and node-graph compilation (`vn-tools`), editor, cloud saves/networking, settings persistence, and shipping minigame crates beyond the test-only reference timing module.
- **Cooperative vs. preemptive minigame budgets:** Pure single-threaded Rust cannot interrupt an infinite loop inside trusted `MinigameSession::step` code; budget enforcement is cooperative via `work_units` and `max_steps` (preemptive fuel metering belongs to Layer 3 sandboxed WASM if added later).
- **Mid-minigame persistence:** Save during `Mode::Minigame` is rejected rather than snapshotting arbitrary minigame state into `vn-save` v1.
