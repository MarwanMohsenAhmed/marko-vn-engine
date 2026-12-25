# P0 Fix Round Report — `marko-vn-engine` (base `a1fe62c`)

This report documents the nine P0 bug fixes executed against `marko-vn-engine` at `a1fe62c` per `neon-p0-fix-brief.md` and `docs/reviews/layla-deep-review-triage.md`.

- **Workspace tests**: **194 / 194 passing** (baseline: 182; +12 new regression tests across `vn-story`, `vn-save`, and `vn-runtime`).
- **Clippy**: `cargo clippy --workspace --all-targets -- -D warnings` — **0 warnings**.
- **Formatting**: `cargo fmt --check` — **clean**.
- **Dependencies & constraints**: Zero new external dependencies; core crates remain `std`-only, edition 2021, `#![forbid(unsafe_code)]`, deterministic (`BTree*` ordering, no wall clock, no `HashMap` iteration in observable behavior).
- **Slice verification**:
  - `cargo run -p vn-tools -- validate examples/last-night-cafe-slice` -> `OK (0 error(s), 0 warning(s))`
  - `cargo run -p vn-tools -- play examples/last-night-cafe-slice --script examples/last-night-cafe-slice/playthrough.json` -> `15 step(s), final_state_hash=0x4a8ba986c17e2ba4`

---

## Summary of API & Behavioral Breaks (Pre-1.0)

1. **`vn_story::StoryError::ProgramEnded`** (breaking — Fix 1):
   - Field `node: Id` changed to `node: Option<Id>`. Explicit `Instruction::End` reports `Some(node_id)`; implicit fall-off end or empty-stack `Return` reports `None` (matching `state.anchor()`).
2. **`vn_story::StorySnapshot`** (breaking — Fix 1):
   - Added public field `pub ended: bool` to persist whether execution has terminated (distinguishing "not started" from "implicitly ended" when `anchor == None`).
   - Save format compatibility: `"ended"` is serialized in `vn-save` run payloads and defaults to `false` when decoding older saves that omit the field.
3. **`vn_runtime::RuntimeError`** (breaking for exhaustive `match` — Fixes 4 & 8):
   - Added `RuntimeError::ProfileNotLoaded`.
   - Added `RuntimeError::HostHandlerPanicked { phase: StepPhase, effect: Id, message: String }`.
   - Added `RuntimeError::MinigamePanicked { phase: StepPhase, minigame: Id, message: String }`.
4. **Profile save guard** (behavioral break — Fix 4):
   - `Engine::save_profile()` and `EngineCommand::Save { slot }` now return `Err(RuntimeError::ProfileNotLoaded)` without writing any file if an on-disk profile exists and `load_profile()` has not been called on this `Engine` instance (or since the last `attach_save_store()`). Existing test `save_load_roundtrip_generation_monotonicity_and_backup_fallback` in `crates/vn-runtime/tests/minigame_and_save.rs` was updated to call `eng2.load_profile().unwrap()` before saving.
5. **Load frame reconstruction** (behavioral break — Fix 2):
   - `EngineCommand::Load { slot }` now populates `EngineOutput.frame` and `Engine::current_frame()` with the reconstructed resting frame (`Say`, `Menu`, `Screen`, `End`, or `None` if not started) instead of always setting `current_frame = None`.
6. **Additive non-breaking APIs**:
   - `vn_story::StoryMachine::{is_ended, reconstruct_frame, rendered_menu_snapshot, restore_rendered_menu}`
   - `vn_state::Rollback::clear_redo`
   - `vn_save::{parse_envelope_header, SaveStore::has_profile}`

---

## Detailed Fix Breakdown

### Fix 1: Implicit program end must not restart the program
- **Root cause**: Falling off the end of the node list or executing `Return` on an empty call stack cleared `state.anchor` to `None`, which was indistinguishable from the initial "not started" state. A subsequent `Input::Continue` restarted execution from the program entry point.
- **Design chosen**:
  - Added an explicit `ended: bool` flag to `StoryMachine` and `StorySnapshot` (with `StoryMachine::is_ended()`).
  - Set `ended = true` on explicit `Instruction::End`, empty-stack `Return`, and implicit fall-off past the last node.
  - At the start of `StoryMachine::advance`, if `self.ended` is true, `Continue` and `Choose` immediately return `Err(StoryError::ProgramEnded { node: state.anchor() })` without mutating state.
  - Persisted `"ended"` in `vn-save/src/codec.rs` under the `story` object; on decode, missing `"ended"` defaults to `false` so existing v1 saves continue to load cleanly.
  - Updated `validate_loaded_story_position` in `vn-runtime` to accept `(None, None)` when `ended == true` as a valid ended position.
- **Files changed**:
  - `crates/vn-story/src/error.rs`
  - `crates/vn-story/src/snapshot.rs`
  - `crates/vn-story/src/machine.rs`
  - `crates/vn-save/src/codec.rs`
  - `crates/vn-runtime/src/engine.rs`
  - `crates/vn-story/tests/acceptance_and_hostile.rs`
  - `crates/vn-save/tests/acceptance_and_hostile.rs`
- **Regression tests**:
  - `vn-story`: `p0_1_implicit_falloff_end_does_not_restart_and_persists_across_snapshot`
  - `vn-save`: `p0_1_implicit_end_persists_through_save_load_and_old_saves_default_ended_false`
- **API breaks**: `StoryError::ProgramEnded { node: Option<Id> }`; `StorySnapshot::ended: bool`.

### Fix 2: Resume frame after load
- **Root cause**: `Engine::exec_load` unconditionally cleared `self.current_frame = None`, leaving UI callers with no way to display the resting frame after loading a save without advancing the story by one step.
- **Design chosen**:
  - Added `StoryMachine::reconstruct_frame(&mut self, state: &GameState) -> Result<Option<Frame>, StoryError>` which rebuilds the resting frame (`Say`, `Menu`, `Screen`, `End`, or `None` when unstarted) purely from `state.anchor()`, `self.ended`, and `state` variables. It executes no effects, emits no cues or host commands, and does not mark nodes as seen.
  - For `Menu` frames, option visibility is evaluated against the loaded `GameState` and cached as the active rendered menu snapshot (integrating cleanly with Fix 3).
  - `Engine::exec_load` calls `new_story.reconstruct_frame(&loaded_state)` during pre-commit validation and installs the reconstructed frame into `self.current_frame` (and returns it in `EngineOutput.frame`).
- **Files changed**:
  - `crates/vn-story/src/machine.rs`
  - `crates/vn-runtime/src/engine.rs`
  - `crates/vn-runtime/tests/minigame_and_save.rs`
- **Regression test**:
  - `vn-runtime`: `p0_2_load_reconstructs_resting_say_menu_and_implicit_end_frames`
- **API breaks**: Behavioral change on `EngineCommand::Load { slot }` (now returns and stores the reconstructed resting frame); additive `StoryMachine::reconstruct_frame`.

### Fix 3: Menu choice must resolve against the rendered snapshot
- **Root cause**: `Input::Choose(visible_index)` re-evaluated every option's `condition` against the current `GameState` at click time. If a management command or trigger mutated a condition variable between menu display and choice selection, `visible_index` silently mapped to a different option or went out of range.
- **Design chosen**:
  - Stored `rendered_menu: Option<(Id, Vec<usize>)>` inside `StoryMachine`, recording the menu node ID and the authored indices of options that were visible when the `Menu` frame was produced or reconstructed on load.
  - Cleared `rendered_menu` whenever a non-menu frame is produced or the machine is restored/reset.
  - In `Input::Choose(visible_index)`, resolved against `rendered_menu` whenever its node ID matches the current anchor (judging out-of-range against the rendered list); falls back to evaluating conditions only if no cached snapshot exists (e.g., direct `vn-story` snapshot restore without calling `reconstruct_frame`).
  - Added `rendered_menu_snapshot()` and `restore_rendered_menu()` on `StoryMachine` so `vn-runtime` preserves the rendered menu snapshot across `PairedRollback` (undo/redo), `ActiveMinigame` pre-entry rollback, and `restore_pre_step`.
- **Files changed**:
  - `crates/vn-story/src/machine.rs`
  - `crates/vn-runtime/src/rollback.rs`
  - `crates/vn-runtime/src/engine.rs`
  - `crates/vn-story/tests/acceptance_and_hostile.rs`
  - `crates/vn-runtime/tests/runtime_suite.rs`
- **Regression tests**:
  - `vn-story`: `p0_3_menu_choice_resolves_against_rendered_snapshot_after_state_mutation`
  - `vn-runtime`: `p0_3_runtime_menu_choice_honors_rendered_snapshot_after_management_command`
- **API breaks**: None (additive `rendered_menu_snapshot` / `restore_rendered_menu`).

### Fix 4: Profile overwrite data loss
- **Root cause**: A freshly constructed `Engine` begins with an empty `PersistentProfile`. Calling `save_profile()` or `EngineCommand::Save { slot }` wrote that empty profile directly over any existing on-disk profile, wiping achievements and seen-node history.
- **Design chosen**:
  - Added `SaveStore::has_profile(&self) -> bool`, checking whether either the primary or backup profile file exists on disk (under the store lock).
  - Added `profile_loaded: bool` to `Engine` (initialized `false`, reset to `false` in `attach_save_store`, set to `true` on `load_profile()` and on a successful initial profile save when no profile existed yet).
  - Both `Engine::save_profile` and `Engine::exec_save` check `!self.profile_loaded && store.has_profile()` **before** performing any disk write, returning `Err(RuntimeError::ProfileNotLoaded)` so a paired run+profile save writes neither file.
- **Files changed**:
  - `crates/vn-save/src/store.rs`
  - `crates/vn-runtime/src/error.rs`
  - `crates/vn-runtime/src/engine.rs`
  - `crates/vn-runtime/tests/minigame_and_save.rs`
- **Regression test**:
  - `vn-runtime`: `p0_4_fresh_engine_refuses_profile_overwrite_until_loaded_and_attach_resets_flag`
- **API breaks**: New `RuntimeError::ProfileNotLoaded` variant; behavioral change requiring `load_profile()` before overwriting an existing on-disk profile.

### Fix 5: Backup rotation must never destroy the newest or a future save
- **Root cause**: `SaveStore::atomic_save` checked only whether the primary file parsed as valid JSON/checksum, ignoring generation ordering against the backup and overwriting an unparseable future-version primary.
- **Design chosen**:
  - Added `parse_envelope_header(bytes: &[u8]) -> Result<EnvelopeHeader>` in `vn-save/src/envelope.rs` to inspect format version, kind, and generation without running payload decode or checksum verification.
  - Classified primary and backup files in `SaveStore` into `Missing`, `Valid { generation }`, `FutureVersion { version }`, or `Corrupt { header_generation }`.
  - Enforced downgrade protection before touching disk: if primary is `FutureVersion`, refuse with `SaveError::UnsupportedVersion`; if primary has a readable header generation `>= incoming`, refuse with `SaveError::GenerationRegression`.
  - Rotated `primary -> backup` **only** when primary is `Valid { generation: p_gen }` and backup is `Missing`, `Corrupt`, or `Valid { generation: b_gen }` with `p_gen > b_gen`. A backup with `b_gen >= p_gen` or a `FutureVersion` backup is never overwritten, and a `Corrupt` primary is never rotated over a valid backup.
- **Files changed**:
  - `crates/vn-save/src/envelope.rs`
  - `crates/vn-save/src/store.rs`
  - `crates/vn-save/src/lib.rs`
  - `crates/vn-save/tests/acceptance_and_hostile.rs`
- **Regression test**:
  - `vn-save`: `p0_5_backup_rotation_respects_generation_order_and_protects_future_and_corrupt_saves`
- **API breaks**: None (additive `vn_save::parse_envelope_header`).

### Fix 6: `StoryOnly` redo must not wipe management changes
- **Root cause**: Under `CheckpointPolicy::StoryOnly`, management commands (`Buy`, `Sell`, `Travel`, `Grant`, etc.) intentionally skip recording a rollback checkpoint, but they also left the redo stack intact. Executing `Story -> Undo -> Management -> Redo` restored the pre-undo future snapshot and silently erased the management mutation.
- **Design chosen**:
  - Added `Rollback::clear_redo(&mut self)` in `vn-state` and `PairedRollback::clear_redo(&mut self)` in `vn-runtime`.
  - In `Engine::exec_management_step`, when `checkpoint_policy == CheckpointPolicy::StoryOnly`, call `self.rollback.clear_redo()` on every successful mutating management step so stale future branches cannot be redone over the new state. `AllMutatingSteps` behavior is unchanged.
- **Files changed**:
  - `crates/vn-state/src/rollback.rs`
  - `crates/vn-runtime/src/rollback.rs`
  - `crates/vn-runtime/src/engine.rs`
  - `crates/vn-runtime/tests/runtime_suite.rs`
- **Regression test**:
  - `vn-runtime`: `p0_6_story_only_management_step_after_undo_clears_redo_and_preserves_change`
- **API breaks**: None (additive `Rollback::clear_redo`).

### Fix 7: Save-store locking
- **Root cause**: Concurrent saves (e.g., autosave + manual save sharing a cloned `SaveStore`) could interleave generation checks, backup rotation, and atomic rename, risking generation regression or torn primary/backup pairs.
- **Design chosen**:
  - Added `lock: Arc<Mutex<()>>` to `SaveStore` (preserving `Clone + Send + Sync`) and a helper `lock_store()` that recovers from mutex poisoning via `unwrap_or_else(|p| p.into_inner())` because the mutex guards on-disk files rather than in-memory invariants.
  - Serialized `atomic_save` (check + rotate + write), `load_pair`, `next_run_generation`, `next_profile_generation`, and `has_profile` under the lock.
- **Files changed**:
  - `crates/vn-save/src/store.rs`
  - `crates/vn-save/tests/acceptance_and_hostile.rs`
- **Regression test**:
  - `vn-save`: `p0_7_concurrent_saves_and_loads_are_serialized_with_highest_gen_primary`
- **API breaks**: None.

### Fix 8: Panic boundary at host/minigame dispatch
- **Root cause**: A panic inside a host command handler or minigame factory/step/drop unwound through `Engine::step`, leaving mode, active minigame session, or mutated state inconsistent.
- **Design chosen**:
  - Wrapped host command execution (`dispatch_host_commands`), minigame factory creation (`exec_start_minigame`), minigame `step` (`exec_minigame_input`), and minigame session drop during abort (`abort_minigame_to_pre_entry`) in `std::panic::catch_unwind(std::panic::AssertUnwindSafe(...))`.
  - Extracted panic payload messages (`&str` / `String`, or fallback `"non-string panic payload"`) without installing any global panic hook.
  - On caught panic, restored the exact pre-step (or pre-entry for minigames) `GameState`, `StoryMachine` (including `rendered_menu`), `PersistentProfile`, `current_frame`, and `Mode` (clearing any stuck minigame session), and returned `RuntimeError::HostHandlerPanicked` or `RuntimeError::MinigamePanicked`.
  - **Limitation (`panic = "abort"`)**: Documented on `Engine`, `RuntimeError::HostHandlerPanicked`, and `RuntimeError::MinigamePanicked` that `catch_unwind` cannot intercept panics in builds compiled with `panic = "abort"`, where any panic terminates the process immediately.
- **Files changed**:
  - `crates/vn-runtime/src/error.rs`
  - `crates/vn-runtime/src/engine.rs`
  - `crates/vn-runtime/tests/minigame_and_save.rs`
  - `crates/vn-runtime/tests/runtime_suite.rs`
- **Regression tests**:
  - `vn-runtime`: `p0_8_panicking_host_handler_returns_typed_error_and_restores_state`
  - `vn-runtime`: `p0_8_panicking_minigame_factory_and_step_restore_mode_and_state`
- **API breaks**: New `RuntimeError::HostHandlerPanicked` and `RuntimeError::MinigamePanicked` variants.

### Fix 9: `vn-story::advance` transactional for direct users
- **Root cause**: `StoryMachine::advance` mutated `state`, `profile`, and `self.call_stack` directly while executing menu choice effects and walking non-blocking nodes. If a subsequent step failed (e.g., target menu had no visible options, or an expression failed), a direct `vn-story` caller who fixed the condition and retried would double-apply the earlier choice effects. Additionally, menu choice effects did not increment the shared step counter against `self.step_limit`.
- **Design chosen**:
  - Executed `StoryMachine::advance` against cloned trial copies of `GameState`, `PersistentProfile`, `call_stack`, `ended`, and `rendered_menu`, committing all five back to the caller's references only when `advance_inner` returns `Ok`.
  - Counted each executed menu choice effect toward the shared `steps` counter checked against `self.step_limit`.
  - **Clone cost note (honest trade-off)**: Every `StoryMachine::advance` call now clones `GameState` (variables `BTreeMap`, RNG, clock, scene/anchor), `PersistentProfile` (seen/achievement `BTreeSet`s, persistent vars), `call_stack`, and `rendered_menu`. For VN-scale state (~hundreds of variables and thousands of seen node IDs) at interactive click rates (a few calls per second), this takes microseconds and guarantees exact rollback without undo-log bugs; however, a future high-frequency batch/skip loop or very large profile seen-set could notice the `PersistentProfile` clone if `advance` is called thousands of times per frame. We intentionally chose full trial-copy semantics over a partial undo log to avoid correctness regressions.
- **Files changed**:
  - `crates/vn-story/src/machine.rs`
  - `crates/vn-story/tests/acceptance_and_hostile.rs`
- **Regression test**:
  - `vn-story`: `p0_9_advance_is_transactional_on_error_and_counts_menu_effects_toward_step_limit`
- **API breaks**: None.
