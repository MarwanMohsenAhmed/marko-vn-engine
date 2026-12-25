//! Arabic/RTL text helpers (حودة/نيون critique: shaping is its own
//! project from day one). The shell's text stack (Android
//! StaticLayout / HarfBuzz later) does glyph shaping and BiDi on
//! *logical-order* text; this module owns the parts that must be
//! identical on every shell and headless test:
//!
//! * direction detection for a string,
//! * typewriter reveal that never splits a base letter from its
//!   combining marks (harakat/shadda) or a ZWJ sequence — revealing
//!   a prefix in logical order lets the shaper join letters
//!   correctly at every step instead of flashing isolated forms.

use crate::theme::Direction;

/// True for Arabic-script codepoints (incl. presentation forms).
pub fn is_arabic_char(c: char) -> bool {
    matches!(c as u32,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF
        | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

/// Direction of the first strong character; `None` if neutral only.
pub fn detect_direction(s: &str) -> Option<Direction> {
    for c in s.chars() {
        if is_arabic_char(c) || (0x0590..=0x05FF).contains(&(c as u32)) {
            return Some(Direction::Rtl);
        }
        if c.is_alphabetic() {
            return Some(Direction::Ltr);
        }
    }
    None
}

fn is_combining(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036F | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06ED
        | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

/// Split into reveal clusters: a base char plus following combining
/// marks, and ZWJ-joined sequences kept whole.
pub fn clusters(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut prev_zwj = false;
    for (i, c) in s.char_indices() {
        if i > start && !is_combining(c) && c != '\u{200d}' && !prev_zwj {
            out.push(&s[start..i]);
            start = i;
        }
        prev_zwj = c == '\u{200d}';
    }
    if start < s.len() { out.push(&s[start..]); }
    out
}

/// Typewriter state over logical-order text: reveal `n` clusters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typewriter {
    text: String,
    bounds: Vec<usize>, // byte offset after each cluster
    shown: usize,
}

impl Typewriter {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let mut bounds = Vec::new();
        let mut acc = 0usize;
        for cl in clusters(&text) { acc += cl.len(); bounds.push(acc); }
        Typewriter { text, bounds, shown: 0 }
    }
    pub fn total(&self) -> usize { self.bounds.len() }
    pub fn shown(&self) -> usize { self.shown }
    pub fn done(&self) -> bool { self.shown >= self.bounds.len() }
    /// Advance by `n` clusters; returns the visible logical prefix.
    pub fn advance(&mut self, n: usize) -> &str {
        self.shown = (self.shown + n).min(self.bounds.len());
        self.visible()
    }
    pub fn finish(&mut self) -> &str { self.shown = self.bounds.len(); self.visible() }
    pub fn visible(&self) -> &str {
        if self.shown == 0 { "" } else { &self.text[..self.bounds[self.shown - 1]] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direction_detection() {
        assert_eq!(detect_direction("مرحبا"), Some(Direction::Rtl));
        assert_eq!(detect_direction("123 مرحبا"), Some(Direction::Rtl));
        assert_eq!(detect_direction("hello"), Some(Direction::Ltr));
        assert_eq!(detect_direction("123 !"), None);
    }
    #[test]
    fn clusters_keep_marks_and_zwj() {
        // ب + shadda + fatha is one cluster; reveal never splits it.
        let s = "بَّا";
        let cl = clusters(s);
        assert_eq!(cl.len(), 2);
        assert_eq!(cl[0], "بَّ");
        let mut tw = Typewriter::new(s);
        assert_eq!(tw.advance(1), "بَّ");
        assert!(!tw.done());
        assert_eq!(tw.finish(), s);
        assert!(tw.done());
    }
}
