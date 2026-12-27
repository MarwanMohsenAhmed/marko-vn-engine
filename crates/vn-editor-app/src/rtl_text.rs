//! Arabic/BiDi-aware text editing helpers for `vn-editor-app`.
//!
//! Provides:
//! - Grapheme-cluster caret stepping (`prev_cluster_char_index`, `next_cluster_char_index`)
//!   so cursor movement and deletion never land inside combining tashkeel marks.
//! - Direction-aware visual caret helpers (`visual_left_char_index`, `visual_right_char_index`,
//!   `visual_home_char_index`, `visual_end_char_index`, `move_caret_visual`) that swap
//!   Left/Right in RTL and jump Home/End to visual line start/end.
//! - BiDi run segmentation and selection snapping (`bidi_runs`, `snap_selection_to_clusters`,
//!   `snap_selection_to_bidi_runs`, `split_selection_by_bidi_runs`) so selections align to
//!   both grapheme-cluster and BiDi run boundaries.
//! - [`ClusterTextBuffer`], an [`egui::TextBuffer`] wrapper that makes `Backspace`,
//!   `Delete`, `delete_char_range`, and selection deletion grapheme-cluster-safe.
//! - [`ImeCompositionState`], a persistent cross-frame IME preedit state machine that
//!   stays active until commit/cancel and prevents committing uncommitted preedit on blur.
//! - [`rtl_singleline_edit`], which applies RTL layout, intercepts RTL arrow/Home/End keys
//!   before `egui::TextEdit`, and reports persistent IME composition state.

use std::any::TypeId;
use std::ops::Range;

use egui::text::{CCursor, CCursorRange, CharIndex};
use egui::{Align, Align2, Event, ImeEvent, Key, Layout, Response, TextBuffer, Ui};
use unicode_segmentation::UnicodeSegmentation;
use vn_i18n::Direction;

/// Visual navigation key handled by [`move_caret_visual`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaretKey {
    /// Visual left arrow.
    Left,
    /// Visual right arrow.
    Right,
    /// Visual line start (`Home`).
    Home,
    /// Visual line end (`End`).
    End,
}

/// A contiguous grapheme-cluster-aligned directional run in a BiDi string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BidiRun {
    /// Inclusive logical char-index start.
    pub start: usize,
    /// Exclusive logical char-index end.
    pub end: usize,
    /// Resolved direction of this run.
    pub direction: Direction,
}

/// Returns the char-index start of the grapheme cluster immediately preceding `char_idx`.
#[must_use]
pub fn prev_cluster_char_index(text: &str, char_idx: usize) -> usize {
    if char_idx == 0 {
        return 0;
    }
    let mut cur_chars = 0usize;
    let mut prev_start = 0usize;
    for g in text.graphemes(true) {
        let len = g.chars().count();
        let next_chars = cur_chars + len;
        if char_idx <= next_chars {
            return cur_chars;
        }
        prev_start = cur_chars;
        cur_chars = next_chars;
    }
    prev_start
}

/// Returns the char-index end of the grapheme cluster at or immediately following `char_idx`.
#[must_use]
pub fn next_cluster_char_index(text: &str, char_idx: usize) -> usize {
    let mut cur_chars = 0usize;
    for g in text.graphemes(true) {
        let len = g.chars().count();
        let next_chars = cur_chars + len;
        if char_idx < next_chars {
            return next_chars;
        }
        cur_chars = next_chars;
    }
    cur_chars
}

/// Moves one grapheme cluster visually left for `direction`.
///
/// In LTR, visual left moves logically backward; in RTL, visual left moves logically forward.
#[must_use]
pub fn visual_left_char_index(text: &str, char_idx: usize, direction: Direction) -> usize {
    match direction {
        Direction::Ltr => prev_cluster_char_index(text, char_idx),
        Direction::Rtl => next_cluster_char_index(text, char_idx),
    }
}

/// Moves one grapheme cluster visually right for `direction`.
///
/// In LTR, visual right moves logically forward; in RTL, visual right moves logically backward.
#[must_use]
pub fn visual_right_char_index(text: &str, char_idx: usize, direction: Direction) -> usize {
    match direction {
        Direction::Ltr => next_cluster_char_index(text, char_idx),
        Direction::Rtl => prev_cluster_char_index(text, char_idx),
    }
}

/// Returns the visual line-start char index (`Home`) for the line containing `char_idx`.
///
/// In LTR this is the leftmost edge (logical start of line); in RTL this is the
/// rightmost edge (logical start of line).
#[must_use]
pub fn visual_home_char_index(text: &str, char_idx: usize, _direction: Direction) -> usize {
    let total = text.chars().count();
    let clamped = char_idx.min(total);
    let mut line_start = 0usize;
    for (idx, ch) in text.chars().enumerate() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line_start = idx + 1;
        }
    }
    line_start
}

/// Returns the visual line-end char index (`End`) for the line containing `char_idx`.
///
/// In LTR this is the rightmost edge (logical end of line); in RTL this is the
/// leftmost edge (logical end of line).
#[must_use]
pub fn visual_end_char_index(text: &str, char_idx: usize, _direction: Direction) -> usize {
    let total = text.chars().count();
    let clamped = char_idx.min(total);
    for (idx, ch) in text.chars().enumerate().skip(clamped) {
        if ch == '\n' {
            return idx;
        }
    }
    total
}

/// Computes the next logical char index for a visual navigation `key` under `direction`.
#[must_use]
pub fn move_caret_visual(
    text: &str,
    char_idx: usize,
    key: CaretKey,
    direction: Direction,
) -> usize {
    match key {
        CaretKey::Left => visual_left_char_index(text, char_idx, direction),
        CaretKey::Right => visual_right_char_index(text, char_idx, direction),
        CaretKey::Home => visual_home_char_index(text, char_idx, direction),
        CaretKey::End => visual_end_char_index(text, char_idx, direction),
    }
}

/// Expands a `[start, end)` char-index selection so both endpoints align to UAX #29
/// grapheme-cluster boundaries, preventing orphaned combining marks (tashkeel).
#[must_use]
pub fn snap_selection_to_clusters(text: &str, start: usize, end: usize) -> (usize, usize) {
    let (lo, hi) = if start <= end {
        (start, end)
    } else {
        (end, start)
    };
    if lo == hi {
        return (lo, hi);
    }
    let mut snapped_lo = lo;
    let mut snapped_hi = hi;
    let mut cur = 0usize;
    for g in text.graphemes(true) {
        let next = cur + g.chars().count();
        if lo > cur && lo < next {
            snapped_lo = cur;
        }
        if hi > cur && hi < next {
            snapped_hi = next;
        }
        cur = next;
    }
    (snapped_lo.min(cur), snapped_hi.min(cur))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClusterBidiClass {
    Rtl,
    Ltr,
    Neutral,
}

fn is_strong_rtl_char(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x0590..=0x05FF
            | 0x0600..=0x064A
            | 0x066E..=0x066F
            | 0x0671..=0x06D3
            | 0x06D5
            | 0x06EE..=0x06EF
            | 0x06FA..=0x06FF
            | 0x0700..=0x07FF
            | 0x08A0..=0x08FF
            | 0xFB50..=0xFDFF
            | 0xFE70..=0xFEFF
    )
}

fn is_strong_ltr_or_digit_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c as u32,
            0x00C0..=0x024F | 0x0370..=0x052F | 0x3040..=0x30FF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF
        )
}

fn classify_cluster(cluster: &str) -> ClusterBidiClass {
    for c in cluster.chars() {
        if is_strong_rtl_char(c) {
            return ClusterBidiClass::Rtl;
        }
        if is_strong_ltr_or_digit_char(c) {
            return ClusterBidiClass::Ltr;
        }
    }
    ClusterBidiClass::Neutral
}

/// Segments `text` into contiguous, grapheme-cluster-aligned directional runs.
///
/// Neutral clusters between runs of the same direction inherit that direction;
/// neutrals between opposite directions or at string edges inherit `base_dir`.
#[must_use]
pub fn bidi_runs(text: &str, base_dir: Direction) -> Vec<BidiRun> {
    let mut clusters: Vec<(usize, usize, ClusterBidiClass)> = Vec::new();
    let mut cur = 0usize;
    for g in text.graphemes(true) {
        let len = g.chars().count();
        let next = cur + len;
        clusters.push((cur, next, classify_cluster(g)));
        cur = next;
    }
    if clusters.is_empty() {
        return Vec::new();
    }

    let mut resolved: Vec<Direction> = Vec::with_capacity(clusters.len());
    let mut i = 0usize;
    while i < clusters.len() {
        match clusters[i].2 {
            ClusterBidiClass::Rtl => {
                resolved.push(Direction::Rtl);
                i += 1;
            }
            ClusterBidiClass::Ltr => {
                resolved.push(Direction::Ltr);
                i += 1;
            }
            ClusterBidiClass::Neutral => {
                let run_start = i;
                while i < clusters.len() && clusters[i].2 == ClusterBidiClass::Neutral {
                    i += 1;
                }
                let prev_dir = if run_start > 0 {
                    Some(resolved[run_start - 1])
                } else {
                    None
                };
                let next_dir = clusters.get(i).and_then(|c| match c.2 {
                    ClusterBidiClass::Rtl => Some(Direction::Rtl),
                    ClusterBidiClass::Ltr => Some(Direction::Ltr),
                    ClusterBidiClass::Neutral => None,
                });
                let dir = match (prev_dir, next_dir) {
                    (Some(a), Some(b)) if a == b => a,
                    _ => base_dir,
                };
                for _ in run_start..i {
                    resolved.push(dir);
                }
            }
        }
    }

    let mut runs: Vec<BidiRun> = Vec::new();
    for ((start, end, _), dir) in clusters.into_iter().zip(resolved) {
        if let Some(last) = runs.last_mut() {
            if last.direction == dir && last.end == start {
                last.end = end;
                continue;
            }
        }
        runs.push(BidiRun {
            start,
            end,
            direction: dir,
        });
    }
    runs
}

/// Snaps a `[start, end)` char-index selection to grapheme-cluster boundaries and,
/// when the selection crosses a BiDi run boundary, snaps any partially-covered
/// embedded opposite-direction run to its full run boundary so embedded runs are
/// not torn across a BiDi boundary.
#[must_use]
pub fn snap_selection_to_bidi_runs(
    text: &str,
    start: usize,
    end: usize,
    base_dir: Direction,
) -> (usize, usize) {
    let (mut lo, mut hi) = snap_selection_to_clusters(text, start, end);
    if lo == hi {
        return (lo, hi);
    }
    let runs = bidi_runs(text, base_dir);
    let lo_run = runs.iter().position(|r| lo >= r.start && lo < r.end);
    let hi_run = runs.iter().position(|r| hi > r.start && hi <= r.end);
    if let (Some(li), Some(hi_idx)) = (lo_run, hi_run) {
        if li != hi_idx {
            if runs[li].direction != base_dir {
                lo = runs[li].start;
            }
            if runs[hi_idx].direction != base_dir {
                hi = runs[hi_idx].end;
            }
        }
    }
    (lo, hi)
}

/// Splits a `[start, end)` char-index selection (first snapped to grapheme clusters)
/// at every BiDi run boundary so visual highlighters can render disjoint per-run
/// selection rectangles cleanly.
#[cfg_attr(not(test), allow(dead_code))]
#[must_use]
pub fn split_selection_by_bidi_runs(
    text: &str,
    start: usize,
    end: usize,
    base_dir: Direction,
) -> Vec<BidiRun> {
    let (lo, hi) = snap_selection_to_clusters(text, start, end);
    if lo == hi {
        return Vec::new();
    }
    bidi_runs(text, base_dir)
        .into_iter()
        .filter_map(|run| {
            let seg_start = run.start.max(lo);
            let seg_end = run.end.min(hi);
            if seg_start < seg_end {
                Some(BidiRun {
                    start: seg_start,
                    end: seg_end,
                    direction: run.direction,
                })
            } else {
                None
            }
        })
        .collect()
}

/// Outcome of feeding a frame's IME events into [`ImeCompositionState`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImeFrameTransition {
    /// `true` if IME preedit composition is still active after this frame's events.
    pub composing: bool,
    /// `true` if an `ImeEvent::Commit` ended composition on this frame.
    pub committed: bool,
    /// `true` if composition was cancelled/dismissed (empty preedit or disabled) on this frame.
    pub cancelled: bool,
}

/// Persistent cross-frame IME composition state machine.
///
/// Unlike per-frame event scans, `composing` remains `true` across idle frames
/// until an explicit `ImeEvent::Commit`, an empty `ImeEvent::Preedit` dismissal,
/// `ImeEvent::Disabled`, or focus loss (`on_focus_lost`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImeCompositionState {
    composing: bool,
    preedit_text: String,
}

impl ImeCompositionState {
    /// Creates an idle (non-composing) IME state.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            composing: false,
            preedit_text: String::new(),
        }
    }

    /// Returns `true` while an uncommitted IME preedit string is active.
    #[must_use]
    pub const fn is_composing(&self) -> bool {
        self.composing
    }

    /// Returns the currently active preedit text (empty when idle).
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub fn preedit_text(&self) -> &str {
        self.preedit_text.as_str()
    }

    /// Applies all [`ImeEvent`]s observed during a frame.
    ///
    /// If no IME events arrive on a frame, the previous `composing` state persists.
    pub fn apply_events<'a>(
        &mut self,
        events: impl IntoIterator<Item = &'a ImeEvent>,
    ) -> ImeFrameTransition {
        let mut committed = false;
        let mut cancelled = false;
        for ev in events {
            match ev {
                ImeEvent::Preedit { text, .. } => {
                    if text.is_empty() {
                        if self.composing {
                            cancelled = true;
                        }
                        self.composing = false;
                        self.preedit_text.clear();
                    } else {
                        self.composing = true;
                        self.preedit_text.clone_from(text);
                    }
                }
                ImeEvent::Commit(_) => {
                    self.composing = false;
                    self.preedit_text.clear();
                    committed = true;
                }
                #[allow(deprecated)]
                ImeEvent::Disabled => {
                    if self.composing {
                        cancelled = true;
                    }
                    self.composing = false;
                    self.preedit_text.clear();
                }
                _ => {}
            }
        }
        ImeFrameTransition {
            composing: self.composing,
            committed,
            cancelled,
        }
    }

    /// Cancels any active preedit when the widget loses focus.
    ///
    /// Returns `true` if an uncommitted preedit was active at focus loss so the
    /// caller knows to discard/not commit the preedit text.
    pub fn on_focus_lost(&mut self) -> bool {
        let was_composing = self.composing;
        self.composing = false;
        self.preedit_text.clear();
        was_composing
    }
}

/// Grapheme-cluster-safe [`egui::TextBuffer`] wrapper over `&mut String`.
///
/// Prevents `Backspace`, `Delete`, `delete_char_range`, and selection deletion from
/// splitting Arabic base letters from their combining tashkeel marks or ZWJ sequences.
pub struct ClusterTextBuffer<'a> {
    inner: &'a mut String,
}

impl<'a> ClusterTextBuffer<'a> {
    /// Wraps a mutable string for cluster-safe editing.
    pub fn new(inner: &'a mut String) -> Self {
        Self { inner }
    }
}

impl TextBuffer for ClusterTextBuffer<'_> {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        self.inner.as_str()
    }

    fn insert_text(&mut self, text: &str, char_index: CharIndex) -> usize {
        self.inner.insert_text(text, char_index)
    }

    fn delete_char_range(&mut self, char_range: Range<CharIndex>) {
        let (lo, hi) = snap_selection_to_clusters(
            self.inner.as_str(),
            char_range.start.into(),
            char_range.end.into(),
        );
        if lo < hi {
            self.inner
                .delete_char_range(CharIndex::from(lo)..CharIndex::from(hi));
        }
    }

    fn delete_selected_ccursor_range(&mut self, [min, max]: [CCursor; 2]) -> CCursor {
        let (lo, hi) =
            snap_selection_to_clusters(self.inner.as_str(), min.index.into(), max.index.into());
        self.inner
            .delete_char_range(CharIndex::from(lo)..CharIndex::from(hi));
        CCursor {
            index: CharIndex::from(lo),
            prefer_next_row: true,
        }
    }

    fn delete_previous_char(&mut self, ccursor: CCursor) -> CCursor {
        let cur: usize = ccursor.index.into();
        if cur == 0 {
            return ccursor;
        }
        let prev = prev_cluster_char_index(self.inner.as_str(), cur);
        self.inner
            .delete_char_range(CharIndex::from(prev)..CharIndex::from(cur));
        CCursor {
            index: CharIndex::from(prev),
            prefer_next_row: true,
        }
    }

    fn delete_next_char(&mut self, ccursor: CCursor) -> CCursor {
        let cur: usize = ccursor.index.into();
        let next = next_cluster_char_index(self.inner.as_str(), cur);
        if next > cur {
            self.inner
                .delete_char_range(CharIndex::from(cur)..CharIndex::from(next));
        }
        ccursor
    }

    fn clear(&mut self) {
        self.inner.clear();
    }

    fn replace_with(&mut self, text: &str) {
        self.inner.replace_with(text);
    }

    fn take(&mut self) -> String {
        std::mem::take(self.inner)
    }

    fn type_id(&self) -> TypeId {
        TypeId::of::<ClusterTextBuffer<'static>>()
    }
}

/// Output from [`rtl_singleline_edit`].
pub struct RtlEditResult {
    /// Underlying `egui::TextEdit` response.
    pub response: Response,
    /// `true` while an OS IME preedit composition is persistently active.
    pub ime_composing: bool,
    /// `true` if focus was lost while an uncommitted IME preedit was active
    /// (callers must NOT commit the uncommitted preedit).
    pub ime_cancelled_on_blur: bool,
}

/// Applies a single RTL visual navigation key to `current` cursor range.
fn apply_rtl_caret_key(
    text: &str,
    current: CCursorRange,
    key: CaretKey,
    shift: bool,
) -> CCursorRange {
    let cur_idx: usize = current.primary.index.into();
    let next_idx = move_caret_visual(text, cur_idx, key, Direction::Rtl);
    if shift {
        let anchor_idx: usize = current.secondary.index.into();
        let (lo, hi) = snap_selection_to_bidi_runs(text, anchor_idx, next_idx, Direction::Rtl);
        let (primary, secondary) = if next_idx >= anchor_idx {
            (hi, lo)
        } else {
            (lo, hi)
        };
        CCursorRange::two(
            CCursor::new(CharIndex::from(primary)),
            CCursor::new(CharIndex::from(secondary)),
        )
    } else {
        CCursorRange::one(CCursor::new(CharIndex::from(next_idx)))
    }
}

/// Renders a single-line [`egui::TextEdit`] backed by [`ClusterTextBuffer`],
/// applying RTL right-alignment and direction-aware caret movement (Left/Right/Home/End)
/// when `is_rtl` is `true`, and tracking persistent cross-frame IME composition state.
pub fn rtl_singleline_edit(
    ui: &mut Ui,
    buf: &mut String,
    is_rtl: bool,
    desired_width: f32,
) -> RtlEditResult {
    let edit_id = ui.scope_id().with("rtl_singleline_edit");
    let ime_state_id = edit_id.with("ime_state");
    let had_focus = ui.ctx().memory(|m| m.has_focus(edit_id));

    // Update persistent IME composition state from this frame's IME events when focused.
    let mut ime_state = ui
        .ctx()
        .data_mut(|d| d.get_temp::<ImeCompositionState>(ime_state_id))
        .unwrap_or_default();
    let frame_ime_events: Vec<ImeEvent> = if had_focus {
        ui.ctx().input(|i| {
            i.events
                .iter()
                .filter_map(|ev| match ev {
                    Event::Ime(ime) => Some(ime.clone()),
                    _ => None,
                })
                .collect()
        })
    } else {
        Vec::new()
    };
    let _ = ime_state.apply_events(&frame_ime_events);

    // Intercept RTL navigation keys before egui::TextEdit runs its default LTR movement.
    if is_rtl && had_focus && !ime_state.is_composing() {
        let mut intercepted: Vec<(CaretKey, bool)> = Vec::new();
        ui.ctx().input_mut(|i| {
            i.events.retain(|ev| {
                if let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = ev
                {
                    if !modifiers.ctrl && !modifiers.command && !modifiers.alt {
                        let mapped = match key {
                            Key::ArrowLeft => Some(CaretKey::Left),
                            Key::ArrowRight => Some(CaretKey::Right),
                            Key::Home => Some(CaretKey::Home),
                            Key::End => Some(CaretKey::End),
                            _ => None,
                        };
                        if let Some(ck) = mapped {
                            intercepted.push((ck, modifiers.shift));
                            return false;
                        }
                    }
                }
                true
            });
        });

        if !intercepted.is_empty() {
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), edit_id) {
                let mut range = state.cursor.char_range().unwrap_or_else(|| {
                    CCursorRange::one(CCursor::new(CharIndex::from(buf.chars().count())))
                });
                for (ck, shift) in intercepted {
                    range = apply_rtl_caret_key(buf.as_str(), range, ck, shift);
                }
                state.cursor.set_char_range(Some(range));
                state.store(ui.ctx(), edit_id);
            }
        }
    }

    let mut cluster_buf = ClusterTextBuffer::new(buf);
    let response = if is_rtl {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut cluster_buf)
                    .id(edit_id)
                    .align(Align2::RIGHT_CENTER)
                    .desired_width(desired_width),
            )
        })
        .inner
    } else {
        ui.add(
            egui::TextEdit::singleline(&mut cluster_buf)
                .id(edit_id)
                .align(Align2::LEFT_CENTER)
                .desired_width(desired_width),
        )
    };

    let mut ime_cancelled_on_blur = false;
    if response.lost_focus() {
        ime_cancelled_on_blur = ime_state.on_focus_lost();
    } else if !response.has_focus() && !had_focus {
        let _ = ime_state.on_focus_lost();
    }

    let ime_composing = ime_state.is_composing();
    ui.ctx()
        .data_mut(|d| d.insert_temp(ime_state_id, ime_state));

    RtlEditResult {
        response,
        ime_composing,
        ime_cancelled_on_blur,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Arabic with tashkeel (zero raw Arabic literals):
    // mim+fatha, ra+sukun, ha+fatha, ba+tanween_fath, alef
    const AR_MARHABAN: &str =
        "\u{0645}\u{064e}\u{0631}\u{0652}\u{062d}\u{064e}\u{0628}\u{064b}\u{0627}";
    // Mixed Arabic + Latin + digits BiDi string:
    const AR_BIDI: &str = "\u{0645}\u{0639}\u{0627}\u{0643} 500 VIP";

    #[test]
    fn backspace_over_tashkeel_deletes_whole_cluster_without_orphaning_marks() {
        let mut s = AR_MARHABAN.to_string();
        let mut buf = ClusterTextBuffer::new(&mut s);
        let total_chars = buf.as_str().chars().count(); // 9 scalars, 5 clusters

        // Step 1: delete final alef (1 scalar)
        let c = buf.delete_previous_char(CCursor::new(CharIndex::from(total_chars)));
        assert_eq!(usize::from(c.index), 8);
        assert_eq!(
            buf.as_str(),
            "\u{0645}\u{064e}\u{0631}\u{0652}\u{062d}\u{064e}\u{0628}\u{064b}"
        );

        // Step 2: delete ba+tanween_fath as ONE atomic cluster (2 scalars)
        let c = buf.delete_previous_char(c);
        assert_eq!(usize::from(c.index), 6);
        assert_eq!(
            buf.as_str(),
            "\u{0645}\u{064e}\u{0631}\u{0652}\u{062d}\u{064e}"
        );

        // Step 3: delete ha+fatha as ONE atomic cluster
        let c = buf.delete_previous_char(c);
        assert_eq!(usize::from(c.index), 4);
        assert_eq!(buf.as_str(), "\u{0645}\u{064e}\u{0631}\u{0652}");
    }

    #[test]
    fn forward_delete_over_tashkeel_never_orphans_combining_mark() {
        let mut s = AR_MARHABAN.to_string();
        let mut buf = ClusterTextBuffer::new(&mut s);

        // Deleting at char index 0 must remove BOTH mim and its combining fatha.
        let c = buf.delete_next_char(CCursor::new(CharIndex::from(0)));
        assert_eq!(usize::from(c.index), 0);
        let first_remaining = buf.as_str().chars().next().unwrap();
        assert_eq!(
            first_remaining, '\u{0631}',
            "first char after Delete must be ra, not orphaned fatha"
        );
    }

    #[test]
    fn delete_char_range_snaps_to_cluster_boundaries() {
        let mut s = AR_MARHABAN.to_string();
        let mut buf = ClusterTextBuffer::new(&mut s);
        // Range 1..3 cuts inside mim+fatha (0..2) and ra+sukun (2..4); must snap to 0..4.
        buf.delete_char_range(CharIndex::from(1)..CharIndex::from(3));
        assert_eq!(
            buf.as_str(),
            "\u{062d}\u{064e}\u{0628}\u{064b}\u{0627}",
            "delete_char_range must snap partial-cluster endpoints like its siblings"
        );
    }

    #[test]
    fn caret_stepping_and_selection_snapping_respect_tashkeel_and_bidi_clusters() {
        // Stepping forward from 0 over mim+fatha jumps straight to index 2 (ra+sukun).
        assert_eq!(next_cluster_char_index(AR_MARHABAN, 0), 2);
        assert_eq!(next_cluster_char_index(AR_MARHABAN, 2), 4);
        assert_eq!(prev_cluster_char_index(AR_MARHABAN, 4), 2);
        assert_eq!(prev_cluster_char_index(AR_MARHABAN, 2), 0);

        // Partial-cluster selection (1..3 cuts inside mim+fatha and ra+sukun) snaps to 0..4.
        assert_eq!(snap_selection_to_clusters(AR_MARHABAN, 1, 3), (0, 4));

        // Deleting a partial-cluster selection removes full clusters with zero orphaned marks.
        let mut s = AR_MARHABAN.to_string();
        let mut buf = ClusterTextBuffer::new(&mut s);
        let c = buf.delete_selected_ccursor_range([
            CCursor::new(CharIndex::from(1)),
            CCursor::new(CharIndex::from(3)),
        ]);
        assert_eq!(usize::from(c.index), 0);
        assert_eq!(buf.as_str().chars().next(), Some('\u{062d}'));

        // BiDi string caret stepping walks every logical cluster cleanly.
        let mut idx = 0;
        let len = AR_BIDI.chars().count();
        let mut steps = 0;
        while idx < len {
            let next = next_cluster_char_index(AR_BIDI, idx);
            assert!(next > idx);
            idx = next;
            steps += 1;
        }
        assert_eq!(steps, len);
    }

    #[test]
    fn rtl_arrows_home_end_on_mixed_arabic_latin() {
        let len = AR_BIDI.chars().count(); // 12 chars

        // Home/End jump to visual line start (0) and visual line end (len).
        assert_eq!(
            move_caret_visual(AR_BIDI, 5, CaretKey::Home, Direction::Rtl),
            0
        );
        assert_eq!(
            move_caret_visual(AR_BIDI, 5, CaretKey::End, Direction::Rtl),
            len
        );

        // In RTL, visual Left advances logically (0 -> 1 -> 2), visual Right retreats (2 -> 1 -> 0).
        let after_left = move_caret_visual(AR_BIDI, 0, CaretKey::Left, Direction::Rtl);
        assert_eq!(after_left, 1);
        let after_left_2 = move_caret_visual(AR_BIDI, after_left, CaretKey::Left, Direction::Rtl);
        assert_eq!(after_left_2, 2);
        let after_right = move_caret_visual(AR_BIDI, after_left_2, CaretKey::Right, Direction::Rtl);
        assert_eq!(after_right, 1);

        // In LTR, Left/Right are opposite: Left retreats, Right advances.
        assert_eq!(
            move_caret_visual(AR_BIDI, 2, CaretKey::Left, Direction::Ltr),
            1
        );
        assert_eq!(
            move_caret_visual(AR_BIDI, 2, CaretKey::Right, Direction::Ltr),
            3
        );

        // On tashkeel string in RTL, visual Left jumps whole grapheme cluster (0 -> 2 -> 4).
        assert_eq!(
            move_caret_visual(AR_MARHABAN, 0, CaretKey::Left, Direction::Rtl),
            2
        );
        assert_eq!(
            move_caret_visual(AR_MARHABAN, 2, CaretKey::Left, Direction::Rtl),
            4
        );
        assert_eq!(
            move_caret_visual(AR_MARHABAN, 4, CaretKey::Right, Direction::Rtl),
            2
        );
    }

    #[test]
    fn selection_snapping_and_splitting_across_bidi_boundary() {
        // AR_BIDI = "\u{0645}\u{0639}\u{0627}\u{0643} 500 VIP"
        // Runs under RTL base: [0..5 Rtl, 5..12 Ltr]
        let runs = bidi_runs(AR_BIDI, Direction::Rtl);
        assert_eq!(
            runs,
            vec![
                BidiRun {
                    start: 0,
                    end: 5,
                    direction: Direction::Rtl,
                },
                BidiRun {
                    start: 5,
                    end: 12,
                    direction: Direction::Ltr,
                },
            ]
        );

        // Within-run selection stays exact.
        assert_eq!(
            snap_selection_to_bidi_runs(AR_BIDI, 1, 3, Direction::Rtl),
            (1, 3)
        );
        assert_eq!(
            snap_selection_to_bidi_runs(AR_BIDI, 6, 9, Direction::Rtl),
            (6, 9)
        );

        // Cross-boundary selection (2..7) snaps the torn embedded LTR run to its boundary (2..12).
        assert_eq!(
            snap_selection_to_bidi_runs(AR_BIDI, 2, 7, Direction::Rtl),
            (2, 12)
        );

        // Splitting a cross-boundary selection yields exact per-run segments at boundary 5.
        let segs = split_selection_by_bidi_runs(AR_BIDI, 2, 7, Direction::Rtl);
        assert_eq!(
            segs,
            vec![
                BidiRun {
                    start: 2,
                    end: 5,
                    direction: Direction::Rtl,
                },
                BidiRun {
                    start: 5,
                    end: 7,
                    direction: Direction::Ltr,
                },
            ]
        );
    }

    #[test]
    fn ime_composition_state_persists_across_idle_frames_and_cancels_on_blur() {
        let mut ime = ImeCompositionState::new();
        assert!(!ime.is_composing());

        // Frame 1: preedit starts.
        let t1 = ime.apply_events(&[ImeEvent::Preedit {
            text: "\u{0645}".to_string(),
            active_range_chars: None,
        }]);
        assert!(t1.composing);
        assert!(!t1.committed);
        assert!(ime.is_composing());

        // Frame 2: idle frame with zero IME events — composing MUST persist.
        let t2 = ime.apply_events(&[]);
        assert!(t2.composing);
        assert!(ime.is_composing());
        assert_eq!(ime.preedit_text(), "\u{0645}");

        // Frame 3: focus lost while composing — reports cancellation, never commit.
        assert!(ime.on_focus_lost());
        assert!(!ime.is_composing());
        assert!(ime.preedit_text().is_empty());

        // Subsequent commit cycle: Preedit -> idle -> Commit transitions cleanly to idle + committed.
        let _ = ime.apply_events(&[ImeEvent::Preedit {
            text: "\u{0633}\u{0644}".to_string(),
            active_range_chars: None,
        }]);
        assert!(ime.apply_events(&[]).composing);
        let t_commit = ime.apply_events(&[ImeEvent::Commit(
            "\u{0633}\u{0644}\u{0627}\u{0645}".to_string(),
        )]);
        assert!(!t_commit.composing);
        assert!(t_commit.committed);
        assert!(!ime.is_composing());

        // Empty preedit dismisses composition as cancelled.
        let _ = ime.apply_events(&[ImeEvent::Preedit {
            text: "a".to_string(),
            active_range_chars: None,
        }]);
        let t_cancel = ime.apply_events(&[ImeEvent::Preedit {
            text: String::new(),
            active_range_chars: None,
        }]);
        assert!(!t_cancel.composing);
        assert!(t_cancel.cancelled);
    }
}
