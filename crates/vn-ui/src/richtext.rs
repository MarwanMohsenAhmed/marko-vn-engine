//! Presentation-only rich inline text tag parser (`Sprint 4`).
//!
//! Supports Ren'Py-style inline styling and pacing tags without mutating `GameState`:
//! `{b}..{/b}`, `{i}..{/i}`, `{color=#RRGGBB}..{/color}`, `{cps=N}`, `{w=S}`, `{p}`.
//!
//! Guarantees:
//! - Preserves exact logical UTF-8 order so Arabic shaping, BiDi, and ligatures stay intact.
//! - Never panics on malformed or unclosed tags.

use crate::Color;

/// Style metadata covering a byte range of the stripped plain-text string.
#[derive(Debug, Clone, PartialEq)]
pub struct RichSpan {
    /// Start byte offset inside [`RichText::plain`].
    pub start: usize,
    /// End byte offset inside [`RichText::plain`].
    pub end: usize,
    /// Bold emphasis active.
    pub bold: bool,
    /// Italic emphasis active.
    pub italic: bool,
    /// Optional color override (`{color=#RRGGBB}`).
    pub color: Option<Color>,
    /// Optional characters-per-second pacing override (`{cps=N}`).
    pub cps: Option<f32>,
}

/// Pacing marker (`{w=S}` timed wait or `{p}` click pause) anchored at a byte offset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PacingMark {
    /// Byte offset inside [`RichText::plain`].
    pub byte_offset: usize,
    /// Timed pause in seconds (`None` means wait for click `{p}`).
    pub wait_secs: Option<f32>,
}

/// Parsed presentation-ready rich text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RichText {
    /// Plain logical-order text with all valid inline tags removed (safe for shaping).
    pub plain: String,
    /// Style spans covering non-empty ranges of `plain`.
    pub spans: Vec<RichSpan>,
    /// Ordered pacing markers (`{w=S}`, `{p}`).
    pub marks: Vec<PacingMark>,
}

/// Parses inline `{tag}` markup into [`RichText`], keeping unknown tokens literal
/// (e.g. `{player}` interpolation placeholders stay untouched if unexpanded).
#[must_use]
pub fn parse_rich_text(input: &str) -> RichText {
    let mut plain = String::with_capacity(input.len());
    let mut spans: Vec<RichSpan> = Vec::new();
    let mut marks: Vec<PacingMark> = Vec::new();

    let mut bold = false;
    let mut italic = false;
    let mut color_stack: Vec<Color> = Vec::new();
    let mut cps: Option<f32> = None;

    let mut span_start = 0usize;
    let flush_span = |spans: &mut Vec<RichSpan>,
                      start: usize,
                      end: usize,
                      b: bool,
                      it: bool,
                      c: Option<Color>,
                      rate: Option<f32>| {
        if end > start && (b || it || c.is_some() || rate.is_some()) {
            spans.push(RichSpan {
                start,
                end,
                bold: b,
                italic: it,
                color: c,
                cps: rate,
            });
        }
    };

    let mut rest = input;
    while let Some(open) = rest.find('{') {
        let prefix = &rest[..open];
        plain.push_str(prefix);
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else {
            // Unclosed brace: keep literal text.
            plain.push('{');
            plain.push_str(after_open);
            rest = "";
            break;
        };
        let tag = &after_open[..close];
        let cur_end = plain.len();
        let cur_color = color_stack.last().copied();
        let mut handled = true;

        match tag {
            "b" => {
                flush_span(
                    &mut spans, span_start, cur_end, bold, italic, cur_color, cps,
                );
                bold = true;
                span_start = cur_end;
            }
            "/b" => {
                flush_span(
                    &mut spans, span_start, cur_end, bold, italic, cur_color, cps,
                );
                bold = false;
                span_start = cur_end;
            }
            "i" => {
                flush_span(
                    &mut spans, span_start, cur_end, bold, italic, cur_color, cps,
                );
                italic = true;
                span_start = cur_end;
            }
            "/i" => {
                flush_span(
                    &mut spans, span_start, cur_end, bold, italic, cur_color, cps,
                );
                italic = false;
                span_start = cur_end;
            }
            "/color" => {
                flush_span(
                    &mut spans, span_start, cur_end, bold, italic, cur_color, cps,
                );
                color_stack.pop();
                span_start = cur_end;
            }
            "/cps" => {
                flush_span(
                    &mut spans, span_start, cur_end, bold, italic, cur_color, cps,
                );
                cps = None;
                span_start = cur_end;
            }
            "p" => {
                marks.push(PacingMark {
                    byte_offset: cur_end,
                    wait_secs: None,
                });
            }
            _ => {
                if let Some(hex) = tag.strip_prefix("color=") {
                    if let Some(c) = parse_hex_color(hex) {
                        flush_span(
                            &mut spans, span_start, cur_end, bold, italic, cur_color, cps,
                        );
                        color_stack.push(c);
                        span_start = cur_end;
                    } else {
                        handled = false;
                    }
                } else if let Some(val) = tag.strip_prefix("cps=") {
                    if let Ok(rate) = val.parse::<f32>() {
                        if rate.is_finite() && rate >= 0.0 {
                            flush_span(
                                &mut spans, span_start, cur_end, bold, italic, cur_color, cps,
                            );
                            cps = Some(rate);
                            span_start = cur_end;
                        } else {
                            handled = false;
                        }
                    } else {
                        handled = false;
                    }
                } else if let Some(val) = tag.strip_prefix("w=") {
                    if let Ok(secs) = val.parse::<f32>() {
                        if secs.is_finite() && secs >= 0.0 {
                            marks.push(PacingMark {
                                byte_offset: cur_end,
                                wait_secs: Some(secs),
                            });
                        } else {
                            handled = false;
                        }
                    } else {
                        handled = false;
                    }
                } else {
                    handled = false;
                }
            }
        }

        if !handled {
            plain.push('{');
            plain.push_str(tag);
            plain.push('}');
        }
        rest = &after_open[close + 1..];
    }

    plain.push_str(rest);
    flush_span(
        &mut spans,
        span_start,
        plain.len(),
        bold,
        italic,
        color_stack.last().copied(),
        cps,
    );

    RichText {
        plain,
        spans,
        marks,
    }
}

fn parse_hex_color(hex: &str) -> Option<Color> {
    let digits = hex.strip_prefix('#')?;
    // Guard against multi-byte UTF-8 inputs whose byte length happens to be 6 or 8
    // (e.g. Arabic or emoji), which would otherwise panic on ASCII byte slicing.
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if digits.len() == 6 {
        let r = u8::from_str_radix(&digits[0..2], 16).ok()?;
        let g = u8::from_str_radix(&digits[2..4], 16).ok()?;
        let b = u8::from_str_radix(&digits[4..6], 16).ok()?;
        Some(Color::rgb(r, g, b))
    } else if digits.len() == 8 {
        let r = u8::from_str_radix(&digits[0..2], 16).ok()?;
        let g = u8::from_str_radix(&digits[2..4], 16).ok()?;
        let b = u8::from_str_radix(&digits[4..6], 16).ok()?;
        let a = u8::from_str_radix(&digits[6..8], 16).ok()?;
        Some(Color::rgba(r, g, b, a))
    } else {
        None
    }
}
