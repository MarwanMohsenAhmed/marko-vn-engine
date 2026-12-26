# Phase 5 Fix — Frame-Local Variable Startup Validation Report

## 1. Root Cause & Fix Summary

Phase 5 startup validation (`validate_startup` in `crates/vn-runtime/src/engine.rs`) checked every variable in `Program::read_vars()` strictly against `known_vars` (`owned_vars ∪ program.written_vars() ∪ external_vars`). Because `Instruction::Let` targets and `LabelDef::params` formal parameters are frame-scoped locals (never written to global `GameState`), any story program reading a `Let` local or parameterized `Call` argument without declaring it globally was rejected at startup with `StartupIssue::UndeclaredConditionVar { owner: ConditionOwner::Story, .. }`.

Fix applied:
- **`crates/vn-story/src/program.rs`**: Added `Program::local_vars(&self) -> Vec<Id>`, returning the sorted, deduplicated union of all `Instruction::Let` targets and `LabelDef::params` formal parameters. `written_vars()`, `read_vars()`, and `referenced_vars()` remain unchanged.
- **`crates/vn-story/src/lib.rs`**: Documented `Program::local_vars` in the crate-level overview.
- **`crates/vn-runtime/src/engine.rs`**: In `validate_startup` step 3c (story read-var check only), collected `story_local_vars` from `bundle.program.local_vars()` and allowed `known_vars.contains(&var) || story_local_vars.contains(&var)`. Global `known_vars` remains strictly `owned_vars ∪ program.written_vars() ∪ external_vars`, so World, Sim, Achievement, minigame outcome, and save-state validation continue to reject frame-local names and undeclared globals.
- **`crates/vn-story/tests/acceptance_and_hostile.rs`**: Added `phase5_fix_program_local_vars_collects_let_targets_and_label_params_only`.
- **`crates/vn-runtime/tests/phase5_runtime_and_hostile.rs`**: Added 3 hostile tests:
  - `phase5_fix_hostile_let_program_starts_and_keeps_global_known_strict`
  - `phase5_fix_hostile_parameterized_call_starts_and_keeps_global_known_strict`
  - `phase5_fix_hostile_misspelled_global_still_fails_alongside_locals`

## 2. Verification & Exact Test Counts

- `cargo fmt --all -- --check` — **PASS** (0 diffs)
- `cargo clippy --workspace --all-targets -- -D warnings` — **PASS** (0 warnings)
- `cargo test --workspace` — **PASS** (**261 passed, 0 failed** across all 13 crates):
  - `vn-runtime`: **38 passed, 0 failed** (9 `minigame_and_save` + 12 `phase5_runtime_and_hostile` + 17 `runtime_suite`)
  - `vn-story`: **31 passed, 0 failed** (7 unit + 24 integration)
  - `vn-actor`: 19 passed (6 unit + 13 integration)
  - `vn-core`: 38 passed (28 unit + 10 integration)
  - `vn-gpu`: 1 passed
  - `vn-i18n`: 5 passed
  - `vn-media`: 3 passed
  - `vn-save`: 22 passed (4 unit + 13 `acceptance_and_hostile` + 5 `phase4_v2_and_hostile`)
  - `vn-sim`: 22 passed (2 unit + 20 integration)
  - `vn-state`: 25 passed (13 unit + 12 integration)
  - `vn-tools`: 17 passed
  - `vn-ui`: 14 passed (8 unit + 6 `phase8_hostile`)
  - `vn-world`: 26 passed (6 unit + 20 integration)
- `target/` deleted before packaging.
