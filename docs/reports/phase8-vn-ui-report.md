# Phase 8 — `vn-ui` Implementation Report

## 1. Scope & Files Changed

Phase 8 only (independent, std-only, zero dependencies in `vn-ui`):

- `crates/vn-ui/src/lib.rs` — Core Phase 8 features, RTL/LTR symmetry fixes, clip stack, widgets, and Unicode-escaped test literals.
- `crates/vn-ui/tests/phase8_hostile.rs` — Hostile integration test suite for RTL/LTR symmetry, scrolled hit clipping, balanced nested/empty clips, and slider/progress NaN/Inf/degenerate clamping.
- `crates/vn-gpu/src/lib.rs` — Minimal stub arms for `Icon::Custom(_)` and `DrawCmd::PushClip { .. } | DrawCmd::PopClip` so workspace builds stay green.
- `docs/reports/phase8-vn-ui-report.md` — This report.

## 2. Implemented Changes

1. **RTL Icon-Button Fix & Computed Symmetric Rects (`crates/vn-ui/src/lib.rs`)**
   - Fixed RTL icon buttons emitting `Align::End` (which pushed text away from the right-aligned icon) to emit `Align::Start` in both LTR and RTL.
   - Replaced hardcoded pixel offsets (`13.0`, `21.0`, `23.0`, `2.0`, `-1.0`, `-2.0`) with computed geometry derived from `r` and `icon_size` (`pad`, `gap`, `leading`, `text_w`, `r.center().1`), guaranteeing exact horizontal mirror symmetry and zero icon/text overlap across button styles and widths.
   - Computed `ButtonStyle::Underline` underline inset and active indicator dot from `r` rather than hardcoded offsets.

2. **`PushClip` / `PopClip` & `ScrollView` Hit-Test Clipping (`crates/vn-ui/src/lib.rs`)**
   - Added `DrawCmd::PushClip { rect }` and `DrawCmd::PopClip`.
   - Added `Rect::intersect`, clamping disjoint intersections to a zero-area rect inside `self` so nested clips can never escape parent bounds or GPU scissor limits.
   - Added `Widget::ScrollView { scroll_x, scroll_y }` plus `Node::scroll_view`, `with_scroll`, `with_scroll_x`, `with_scroll_y` (sanitizing negative/non-finite offsets to `0.0`).
   - Extended `Placed<'a>` with `pub clip: Option<Rect>` propagated and intersected down nested `ScrollView`s during `resolve`.
   - Updated `draw_list` with a `clip_depths` stack that pairs every `PushClip` with a `PopClip` as depth unwinds and at end-of-list, guaranteeing balanced clip stacks for empty, nested, and disjoint scroll views.
   - Updated `hit_test` to require `item.clip.is_none_or(|c| c.contains(px, py))`, ignoring hits on scrolled-out or clipped portions of children and preventing them from stealing hits from siblings outside the `ScrollView`.

3. **New Widgets: `Slider`, `ProgressBar`, `Toggle` (`crates/vn-ui/src/lib.rs`)**
   - Added `Widget::Slider { value, min, max, enabled }`, `Node::slider`, and pure helpers `slider_clamp`, `slider_ratio` (`f64` span arithmetic to avoid `f32` overflow), and `slider_value_from_x` (direction-aware). Both construction and `draw_list` clamp `NaN`, `±Inf`, out-of-range values, and degenerate bounds (`min >= max` or non-finite).
   - Added `Widget::ProgressBar { progress, color }` and `Node::progress_bar` (extending `Node::with_color`), with `NaN`/`±Inf` clamping to `0.0..=1.0` and LTR/RTL fill symmetry.
   - Added `Widget::Toggle { label, checked, enabled }` and `Node::toggle` with LTR/RTL track, knob, and `Align::Start` label symmetry.
   - Added `Node::is_interactive()` (enabled `Button`, `Slider`, `Toggle`) used by `hit_test` and `focus_order` while preserving `Node::is_enabled_button()`.

4. **`Label::reveal_chars`, `SafeAreaInsets`, `Icon::Custom` (`crates/vn-ui/src/lib.rs`)**
   - Added `reveal_chars: Option<usize>` to `Widget::Label`, `Node::with_reveal_chars`, and UTF-8-safe `slice_reveal_chars(&str, usize)`.
   - Added `SafeAreaInsets { top, right, bottom, left }` (`ZERO`, `new`, `uniform`, `apply`), `Rect::inset_safe_area`, and `resolve_with_safe_area`, sanitizing negative/non-finite insets to `0.0` and clamping sizes at `0.0`.
   - Added `Icon::Custom(u32)` while keeping `Icon: Copy + Clone + Debug + PartialEq + Eq + Hash`.

5. **Arabic Test Literals to Escapes & Minimal GPU Stub Arms**
   - Replaced all raw Arabic string literals in `crates/vn-ui/src/lib.rs` tests with `\u{XXXX}` Unicode escapes; verified 0 Arabic codepoints across `crates/vn-ui/**/*.rs` and `crates/vn-gpu/**/*.rs`.
   - Added minimal stub match arms in `crates/vn-gpu/src/lib.rs` (`Icon::Custom(_) => 11.0`, `DrawCmd::PushClip { .. } | DrawCmd::PopClip => {}`).

## 3. Verification Commands & Exact Test Counts

- `cargo fmt -p vn-ui -p vn-gpu -- --check` — **PASS** (0 diffs)
- `cargo clippy -p vn-ui --all-targets -- -D warnings` — **PASS** (0 warnings)
- `cargo clippy -p vn-gpu --all-targets --offline -- -D warnings` — **PASS** (0 warnings)
- `cargo test -p vn-ui` — **PASS** (**14 passed, 0 failed**: 8 unit tests + 6 hostile integration tests)
- Arabic `.rs` scan (`crates/vn-ui`, `crates/vn-gpu`) — **PASS** (**0** Arabic codepoints)
- Dependencies in `crates/vn-ui/Cargo.toml` — **0** (std-only)
