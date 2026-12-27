# Phase D Narrow Fix Round Report

## Scope

Narrow fix round addressing the reviewer findings from `fixD-fix-brief.md` on top of `engine-phaseD.zip` without regressing Phase A/B/C/D invariants (shaped-cluster reveal, `.vnbundle` v1/v2 compatibility, zero raw Arabic literals in `.rs`, zero placeholders, unchanged determinism).

## Fixes Implemented

### HIGH 1 — Direction-Aware Caret & BiDi Selection (`crates/vn-editor-app/src/rtl_text.rs`)
- Added `CaretKey` (`Left`, `Right`, `Home`, `End`) and `vn_i18n::Direction`-aware helpers:
  - `visual_left_char_index`, `visual_right_char_index`, `visual_home_char_index`, `visual_end_char_index`, and `move_caret_visual` (swaps visual Left/Right in RTL; jumps Home/End to visual line start/end).
- Added BiDi run segmentation and selection snapping:
  - `BidiRun`, `bidi_runs`, `snap_selection_to_bidi_runs`, and `split_selection_by_bidi_runs` (grapheme-cluster-aligned directional runs with UAX #9 neutral resolution).
- Wired RTL key interception (`ArrowLeft`, `ArrowRight`, `Home`, `End`, with and without `Shift`) into `rtl_singleline_edit` before `egui::TextEdit` runs its default LTR movement, updating `egui::TextEditState` cursor ranges cleanly.
- Added unit tests: `rtl_arrows_home_end_on_mixed_arabic_latin`, `selection_snapping_and_splitting_across_bidi_boundary`.

### HIGH 2 — Persistent IME Composition State & Cell-Switch Integrity (`rtl_text.rs`, `i18n_panel.rs`)
- Added `ImeCompositionState` + `ImeFrameTransition` in `rtl_text.rs`, persisted per widget `egui::Id` across frames until `ImeEvent::Commit`, empty `ImeEvent::Preedit` dismissal, `ImeEvent::Disabled`, or `on_focus_lost`.
- Replaced ad-hoc `active_cell` handling in `crates/vn-editor-app/src/i18n_panel.rs` with `CellEditTracker`:
  - Tracks `clean_text` separately from live preedit text so focus loss during IME composition never commits uncommitted preedit.
  - Flushes the previous active cell before switching to a newly focused cell, and only finalizes `lost_focus` when `(key, locale)` matches the active cell — eliminating A→B data loss regardless of row iteration order.
- Added unit tests: `ime_composition_state_persists_across_idle_frames_and_cancels_on_blur`, `switching_cell_a_to_b_preserves_a_edit_regardless_of_iteration_order`, `switching_cell_a_to_b_top_to_bottom_commits_a_and_activates_b`, `ime_preedit_never_commits_on_focus_loss_and_commits_after_real_commit`.

### MEDIUM 1 — Typewriter Reveal Wired in Playback (`vn-player`, `vn-app`, `vn-editor-app`)
- Added presentation-only cluster-boundary typewriter reveal state to `vn_player::PlaySession` (`DEFAULT_TYPEWRITER_CPS`, `typewriter_speed`, `set_typewriter_speed`, `current_reveal_clusters`, `reveal_total_clusters`, `is_reveal_complete`, `complete_reveal`, `tick_typewriter`, `advance_or_complete`) and wired `Node::with_reveal_chars(self.current_reveal_clusters())` in `PlaySession::build_ui_tree`.
- Wired `tick_typewriter` and `advance_or_complete` identically into both `crates/vn-app/src/main.rs` (`about_to_wait` frame tick + click/Space/Enter) and `crates/vn-editor-app/src/viewport.rs` (`stable_dt` tick + Continue button + viewport click).
- Added integration test: `typewriter_reveal_progresses_by_clusters_advance_completes_and_full_equals_original` in `crates/vn-player/tests/player_session_tests.rs`.

### MEDIUM 2 — Documentation Drift & Repo Docs
- `README.md`: Updated export section to match `EditorError::UnsupportedExport` for `export_android_pack` and `export_web_pack`.
- `docs/api/vn-bundle.md`: Updated `BUNDLE_FORMAT_VERSION` from `1` to `2` (noting v1/v2 decoder compatibility).
- `docs/api/README.md`: Updated crate index and totals from `15` to `20` crates.
- Added `docs/reports/phaseD-report.md` (this report) and `docs/manual-qa-t01-t12.md` (manual QA checklist T01–T12).

### LOW — `vn-gpu` RGBA Equality & `delete_char_range` Cluster Snap
- `crates/vn-editor-app/src/rtl_text.rs`: Updated `ClusterTextBuffer::delete_char_range` to snap endpoints via `snap_selection_to_clusters` like its siblings; added `delete_char_range_snaps_to_cluster_boundaries`.
- `crates/vn-gpu/tests/phase9_headless.rs`: Added `rgba_equality_reveal_some_total_matches_none` asserting byte-for-byte RGBA equality between `reveal_clusters = Some(total)` (both inline on `DrawCmd::Text` and via `render_to_rgba_with_reveals`) and `reveal_clusters = None`.

## Verification Summary

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Pass (0 diffs) |
| `cargo clippy --workspace --all-targets -- -D warnings` | Pass (0 warnings, 0 errors) |
| `cargo test --workspace --no-fail-fast` | **391 passed, 7 failed, 0 ignored** across 75 suites (all 7 failures are expected stripped-asset `examples/last-night-cafe-slice` tests) |
| `VN_GPU_REQUIRE_ADAPTER=1 cargo test -p vn-gpu` | **14 passed, 0 failed, 0 ignored** (9 unit + 5 headless integration, including `rgba_equality_reveal_some_total_matches_none`) |
| `cargo test -p vn-audio --features android` | **6 passed, 0 failed, 0 ignored** |
| Raw Arabic literals scan (`crates/**/*.rs`) | **0 hits** |

### Expected 7 Stripped-Asset Slice Failures
1. `opens_slice_supports_multilingual_locales_and_undo_redo`
2. `graph_doc_loads_slice_story_and_virtual_fs_overlay_validates`
3. `play_session_eval_rhai_is_transactional`
4. `play_session_runs_and_switches_locales_with_draw_list`
5. `slice_playthrough_hits_exact_baseline_state_hash`
6. `slice_passes_budget_gate_and_exports_windows_folder`
7. `nvl_mode_accessibility_announcement_and_bidi_corpus_work`

See `docs/manual-qa-t01-t12.md` for the full T01–T12 desktop manual QA checklist.
