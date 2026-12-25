//! Strict, hostile-input-safe JSON parser and deterministic compact JSON writer.
//!
//! This module is hand-rolled for the `vn-save` schema with zero external
//! dependencies:
//! - Rejects duplicate object keys, non-integer numbers, leading zeros,
//!   unescaped control characters, invalid escapes, lone UTF-16 surrogates,
//!   trailing data, integer overflow, and nesting deeper than [`MAX_JSON_DEPTH`].
//! - Produces deterministic compact UTF-8 JSON with no insignificant whitespace.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::error::{ParseErrorKind, Result, SaveError};

/// Maximum permitted JSON container nesting depth (`{` and `[`).
pub const MAX_JSON_DEPTH: usize = 64;

/// A strictly parsed JSON value for `vn-save` payloads and migrations.
///
/// Only integer numbers are permitted by the schema; floating-point JSON
/// numbers and exponents are rejected at parse time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonValue {
    /// JSON `null`.
    Null,
    /// JSON `true` or `false`.
    Bool(bool),
    /// Strict JSON integer (`i64`).
    Int(i64),
    /// Decoded UTF-8 JSON string.
    Str(String),
    /// Ordered JSON array.
    Array(Vec<JsonValue>),
    /// JSON object with unique keys stored in deterministic key order.
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    /// Returns a static JSON type name for diagnostics.
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "bool",
            Self::Int(_) => "integer",
            Self::Str(_) => "string",
            Self::Array(_) => "array",
            Self::Object(_) => "object",
        }
    }
}

/// Parses a complete UTF-8 JSON document strictly according to `vn-save` rules.
pub fn parse_json(input: &str) -> Result<JsonValue> {
    let mut parser = Parser {
        input,
        bytes: input.as_bytes(),
        pos: 0,
        depth: 0,
    };
    parser.skip_ws();
    let value = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos < parser.bytes.len() {
        return Err(SaveError::Parse {
            offset: parser.pos,
            kind: ParseErrorKind::TrailingData,
        });
    }
    Ok(value)
}

struct Parser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn err(&self, offset: usize, kind: ParseErrorKind) -> SaveError {
        SaveError::Parse { offset, kind }
    }

    fn parse_value(&mut self) -> Result<JsonValue> {
        let Some(b) = self.peek() else {
            return Err(self.err(self.pos, ParseErrorKind::UnexpectedEof));
        };
        match b {
            b'n' => self.parse_literal(b"null", JsonValue::Null),
            b't' => self.parse_literal(b"true", JsonValue::Bool(true)),
            b'f' => self.parse_literal(b"false", JsonValue::Bool(false)),
            b'"' => self.parse_string().map(JsonValue::Str),
            b'[' => self.parse_array(),
            b'{' => self.parse_object(),
            b'-' | b'0'..=b'9' => self.parse_int().map(JsonValue::Int),
            other => Err(self.err(self.pos, ParseErrorKind::UnexpectedByte(other))),
        }
    }

    fn parse_literal(&mut self, expected: &[u8], value: JsonValue) -> Result<JsonValue> {
        let start = self.pos;
        if self.bytes.len().saturating_sub(self.pos) < expected.len() {
            return Err(self.err(start, ParseErrorKind::UnexpectedEof));
        }
        if &self.bytes[self.pos..self.pos + expected.len()] != expected {
            return Err(self.err(start, ParseErrorKind::UnexpectedByte(self.bytes[start])));
        }
        self.pos += expected.len();
        Ok(value)
    }

    fn parse_array(&mut self) -> Result<JsonValue> {
        let open_pos = self.pos;
        self.depth += 1;
        if self.depth > MAX_JSON_DEPTH {
            return Err(self.err(
                open_pos,
                ParseErrorKind::NestingLimitExceeded {
                    limit: MAX_JSON_DEPTH,
                },
            ));
        }
        self.pos += 1; // consume '['
        self.skip_ws();

        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(JsonValue::Array(items));
        }

        loop {
            let item = self.parse_value()?;
            items.push(item);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws();
                }
                Some(b']') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(JsonValue::Array(items));
                }
                Some(other) => {
                    return Err(self.err(self.pos, ParseErrorKind::UnexpectedByte(other)));
                }
                None => return Err(self.err(self.pos, ParseErrorKind::UnexpectedEof)),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue> {
        let open_pos = self.pos;
        self.depth += 1;
        if self.depth > MAX_JSON_DEPTH {
            return Err(self.err(
                open_pos,
                ParseErrorKind::NestingLimitExceeded {
                    limit: MAX_JSON_DEPTH,
                },
            ));
        }
        self.pos += 1; // consume '{'
        self.skip_ws();

        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(JsonValue::Object(map));
        }

        loop {
            let key_pos = self.pos;
            if self.peek() != Some(b'"') {
                return match self.peek() {
                    Some(other) => Err(self.err(key_pos, ParseErrorKind::UnexpectedByte(other))),
                    None => Err(self.err(key_pos, ParseErrorKind::UnexpectedEof)),
                };
            }
            let key = self.parse_string()?;
            self.skip_ws();
            match self.peek() {
                Some(b':') => {
                    self.pos += 1;
                    self.skip_ws();
                }
                Some(other) => {
                    return Err(self.err(self.pos, ParseErrorKind::UnexpectedByte(other)));
                }
                None => return Err(self.err(self.pos, ParseErrorKind::UnexpectedEof)),
            }
            let value = self.parse_value()?;
            if map.contains_key(&key) {
                return Err(self.err(key_pos, ParseErrorKind::DuplicateKey(key)));
            }
            map.insert(key, value);

            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws();
                }
                Some(b'}') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(JsonValue::Object(map));
                }
                Some(other) => {
                    return Err(self.err(self.pos, ParseErrorKind::UnexpectedByte(other)));
                }
                None => return Err(self.err(self.pos, ParseErrorKind::UnexpectedEof)),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String> {
        self.pos += 1; // consume opening '"'
        let mut out = String::new();
        let mut chunk_start = self.pos;

        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            match b {
                b'"' => {
                    out.push_str(&self.input[chunk_start..self.pos]);
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    out.push_str(&self.input[chunk_start..self.pos]);
                    self.pos += 1;
                    self.parse_escape(&mut out)?;
                    chunk_start = self.pos;
                }
                0x00..=0x1F => {
                    return Err(self.err(self.pos, ParseErrorKind::UnescapedControlChar(b)));
                }
                _ => {
                    self.pos += 1;
                }
            }
        }
        Err(self.err(self.pos, ParseErrorKind::UnexpectedEof))
    }

    fn parse_escape(&mut self, out: &mut String) -> Result<()> {
        let esc_pos = self.pos;
        let Some(b) = self.peek() else {
            return Err(self.err(esc_pos, ParseErrorKind::UnexpectedEof));
        };
        self.pos += 1;
        match b {
            b'"' => out.push('"'),
            b'\\' => out.push('\\'),
            b'/' => out.push('/'),
            b'b' => out.push('\u{0008}'),
            b'f' => out.push('\u{000C}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'u' => {
                let code = self.parse_hex_u16(esc_pos)?;
                if (0xD800..=0xDBFF).contains(&code) {
                    // High surrogate must be followed immediately by \uXXXX low surrogate.
                    if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                        return Err(self.err(esc_pos, ParseErrorKind::LoneSurrogate(code)));
                    }
                    let low_pos = self.pos + 1;
                    self.pos += 2;
                    let low = self.parse_hex_u16(low_pos)?;
                    if !(0xDC00..=0xDFFF).contains(&low) {
                        return Err(self.err(esc_pos, ParseErrorKind::LoneSurrogate(code)));
                    }
                    let combined =
                        0x1_0000 + ((u32::from(code) - 0xD800) << 10) + (u32::from(low) - 0xDC00);
                    let ch = char::from_u32(combined)
                        .ok_or_else(|| self.err(esc_pos, ParseErrorKind::LoneSurrogate(code)))?;
                    out.push(ch);
                } else if (0xDC00..=0xDFFF).contains(&code) {
                    return Err(self.err(esc_pos, ParseErrorKind::LoneSurrogate(code)));
                } else {
                    let ch = char::from_u32(u32::from(code))
                        .ok_or_else(|| self.err(esc_pos, ParseErrorKind::InvalidHexEscape))?;
                    out.push(ch);
                }
            }
            _ => return Err(self.err(esc_pos, ParseErrorKind::InvalidEscape)),
        }
        Ok(())
    }

    fn parse_hex_u16(&mut self, err_pos: usize) -> Result<u16> {
        if self.bytes.len().saturating_sub(self.pos) < 4 {
            return Err(self.err(err_pos, ParseErrorKind::InvalidHexEscape));
        }
        let mut value: u16 = 0;
        for &b in &self.bytes[self.pos..self.pos + 4] {
            let digit = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => return Err(self.err(err_pos, ParseErrorKind::InvalidHexEscape)),
            };
            value = (value << 4) | digit;
        }
        self.pos += 4;
        Ok(value)
    }

    fn parse_int(&mut self) -> Result<i64> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(self.err(digits_start, ParseErrorKind::LeadingZero));
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            Some(other) => {
                return Err(self.err(self.pos, ParseErrorKind::UnexpectedByte(other)));
            }
            None => return Err(self.err(self.pos, ParseErrorKind::UnexpectedEof)),
        }

        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err(self.err(self.pos, ParseErrorKind::NonIntegerNumber));
        }

        let raw = &self.input[start..self.pos];
        raw.parse::<i64>()
            .map_err(|_| self.err(start, ParseErrorKind::IntegerOverflow))
    }
}

/// Deterministic compact JSON writer with zero insignificant whitespace.
#[derive(Debug, Default)]
pub(crate) struct JsonWriter {
    buf: String,
}

impl JsonWriter {
    pub(crate) fn new() -> Self {
        Self { buf: String::new() }
    }

    pub(crate) fn into_string(self) -> String {
        self.buf
    }

    pub(crate) fn push_raw(&mut self, s: &str) {
        self.buf.push_str(s);
    }

    pub(crate) fn push_char(&mut self, ch: char) {
        self.buf.push(ch);
    }

    pub(crate) fn write_key(&mut self, key: &str, comma: bool) {
        if comma {
            self.buf.push(',');
        }
        self.write_str(key);
        self.buf.push(':');
    }

    pub(crate) fn write_bool(&mut self, value: bool) {
        self.buf.push_str(if value { "true" } else { "false" });
    }

    pub(crate) fn write_u32(&mut self, value: u32) {
        let _ = write!(self.buf, "{value}");
    }

    pub(crate) fn write_u64_str(&mut self, value: u64) {
        self.buf.push('"');
        let _ = write!(self.buf, "{value}");
        self.buf.push('"');
    }

    pub(crate) fn write_i64_str(&mut self, value: i64) {
        self.buf.push('"');
        let _ = write!(self.buf, "{value}");
        self.buf.push('"');
    }

    pub(crate) fn write_str(&mut self, value: &str) {
        self.buf.push('"');
        for ch in value.chars() {
            match ch {
                '"' => self.buf.push_str("\\\""),
                '\\' => self.buf.push_str("\\\\"),
                '\u{0008}' => self.buf.push_str("\\b"),
                '\u{000C}' => self.buf.push_str("\\f"),
                '\n' => self.buf.push_str("\\n"),
                '\r' => self.buf.push_str("\\r"),
                '\t' => self.buf.push_str("\\t"),
                c if (c as u32) < 0x20 => {
                    let _ = write!(self.buf, "\\u{:04x}", c as u32);
                }
                c => self.buf.push(c),
            }
        }
        self.buf.push('"');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_escapes_and_surrogate_pairs() {
        let val = parse_json(r#"{"s":"a\nb\tc\"\\\/\b\f\u0041\uD83D\uDE00"}"#).unwrap();
        let JsonValue::Object(map) = val else {
            panic!("expected object");
        };
        assert_eq!(
            map.get("s"),
            Some(&JsonValue::Str(
                "a\nb\tc\"\\/\u{0008}\u{000C}A\u{1F600}".to_string()
            ))
        );
    }

    #[test]
    fn rejects_hostile_json_constructs() {
        assert!(matches!(
            parse_json(r#"{"a":1,"a":2}"#),
            Err(SaveError::Parse {
                kind: ParseErrorKind::DuplicateKey(_),
                ..
            })
        ));
        assert!(matches!(
            parse_json("1.5"),
            Err(SaveError::Parse {
                kind: ParseErrorKind::NonIntegerNumber,
                ..
            })
        ));
        assert!(matches!(
            parse_json("1e5"),
            Err(SaveError::Parse {
                kind: ParseErrorKind::NonIntegerNumber,
                ..
            })
        ));
        assert!(matches!(
            parse_json("01"),
            Err(SaveError::Parse {
                kind: ParseErrorKind::LeadingZero,
                ..
            })
        ));
        assert!(matches!(
            parse_json("9223372036854775808"),
            Err(SaveError::Parse {
                kind: ParseErrorKind::IntegerOverflow,
                ..
            })
        ));
        assert!(matches!(
            parse_json(r#""\uD800""#),
            Err(SaveError::Parse {
                kind: ParseErrorKind::LoneSurrogate(0xD800),
                ..
            })
        ));
        assert!(matches!(
            parse_json(r#""\uDC00""#),
            Err(SaveError::Parse {
                kind: ParseErrorKind::LoneSurrogate(0xDC00),
                ..
            })
        ));
        assert!(matches!(
            parse_json(r#""\x41""#),
            Err(SaveError::Parse {
                kind: ParseErrorKind::InvalidEscape,
                ..
            })
        ));
        assert!(matches!(
            parse_json("\"\x07\""),
            Err(SaveError::Parse {
                kind: ParseErrorKind::UnescapedControlChar(0x07),
                ..
            })
        ));
        assert!(matches!(
            parse_json("{} trailing"),
            Err(SaveError::Parse {
                kind: ParseErrorKind::TrailingData,
                ..
            })
        ));

        let depth_bomb = format!("{}{}", "[".repeat(65), "]".repeat(65));
        assert!(matches!(
            parse_json(&depth_bomb),
            Err(SaveError::Parse {
                kind: ParseErrorKind::NestingLimitExceeded { limit: 64 },
                ..
            })
        ));

        let depth_ok = format!("{}{}", "[".repeat(64), "]".repeat(64));
        assert!(parse_json(&depth_ok).is_ok());
    }
}
