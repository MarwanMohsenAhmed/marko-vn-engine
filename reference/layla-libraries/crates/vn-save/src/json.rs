//! Minimal JSON shared by save slots, persistent store and
//! settings (architecture v2 stage 2): objects, arrays, strings
//! (with \u escapes incl. surrogate pairs), integers, bools, null.
//! Non-integer numbers are rejected — our formats are integer-only
//! (permille volumes/scales). Zero external crates.
//!
//! This was duplicated before stage 2 (save.rs private copy +
//! loader.rs copy settings used); vn-save owns the one copy now.
//! loader.rs keeps its own for game-data parsing until vn-media /
//! converter stage.

use vn_core::error::{Error, Result};

fn invalid(msg: &str) -> Error {
    Error::InvalidSave(msg.to_string())
}

// ------------------------------------------------------- minimal JSON
// Just enough JSON for save files: objects, arrays, strings (with
// \u escapes incl. surrogate pairs), integers, bools, null.
// Non-integer numbers are rejected — saves never contain them.

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub(crate) fn as_int(&self) -> Option<i64> {
        match self { Json::Int(n) => Some(*n), _ => None }
    }
    /// Alias matching the loader Json API settings was written against.
    pub(crate) fn as_i64(&self) -> Option<i64> { self.as_int() }
    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self { Json::Bool(b) => Some(*b), _ => None }
    }
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self { Json::Str(s) => Some(s), _ => None }
    }
    pub(crate) fn as_array(&self) -> Option<&[Json]> {
        match self { Json::Array(items) => Some(items), _ => None }
    }
    pub(crate) fn as_object(&self) -> Option<&[(String, Json)]> {
        match self { Json::Object(pairs) => Some(pairs), _ => None }
    }

    pub(crate) fn parse(text: &str) -> Result<Json> {
        let chars: Vec<char> = text.chars().collect();
        let mut parser = Parser { chars: &chars, pos: 0 };
        parser.skip_ws();
        let value = parser.value()?;
        parser.skip_ws();
        if parser.pos != chars.len() {
            return Err(invalid("trailing data after JSON value"));
        }
        Ok(value)
    }
}

struct Parser<'a> {
    chars: &'a [char],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> { self.chars.get(self.pos).copied() }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() { self.pos += 1; }
        c
    }
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.pos += 1;
        }
    }
    fn expect(&mut self, want: char) -> Result<()> {
        self.skip_ws();
        if self.bump() == Some(want) {
            Ok(())
        } else {
            Err(invalid(&format!("expected {want:?} at offset {}", self.pos)))
        }
    }

    fn value(&mut self) -> Result<Json> {
        self.skip_ws();
        match self.peek() {
            Some('{') => {
                self.bump();
                let mut pairs = Vec::new();
                self.skip_ws();
                if self.peek() == Some('}') {
                    self.bump();
                    return Ok(Json::Object(pairs));
                }
                loop {
                    self.skip_ws();
                    let key = match self.value()? {
                        Json::Str(s) => s,
                        _ => return Err(invalid("object key is not a string")),
                    };
                    self.expect(':')?;
                    let val = self.value()?;
                    pairs.push((key, val));
                    self.skip_ws();
                    match self.bump() {
                        Some(',') => continue,
                        Some('}') => break,
                        _ => return Err(invalid("expected , or } in object")),
                    }
                }
                Ok(Json::Object(pairs))
            }
            Some('[') => {
                self.bump();
                let mut items = Vec::new();
                self.skip_ws();
                if self.peek() == Some(']') {
                    self.bump();
                    return Ok(Json::Array(items));
                }
                loop {
                    items.push(self.value()?);
                    self.skip_ws();
                    match self.bump() {
                        Some(',') => continue,
                        Some(']') => break,
                        _ => return Err(invalid("expected , or ] in array")),
                    }
                }
                Ok(Json::Array(items))
            }
            Some('"') => Ok(Json::Str(self.string()?)),
            Some('t') => self.literal("true", Json::Bool(true)),
            Some('f') => self.literal("false", Json::Bool(false)),
            Some('n') => self.literal("null", Json::Null),
            Some(c) if c == '-' || c.is_ascii_digit() => self.number(),
            _ => Err(invalid(&format!("unexpected character at offset {}", self.pos))),
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Result<Json> {
        for want in word.chars() {
            if self.bump() != Some(want) {
                return Err(invalid("bad literal"));
            }
        }
        Ok(value)
    }

    fn number(&mut self) -> Result<Json> {
        let start = self.pos;
        if self.peek() == Some('-') { self.bump(); }
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.bump();
        }
        if matches!(self.peek(), Some('.' | 'e' | 'E')) {
            return Err(invalid("non-integer numbers are not valid in saves"));
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        text.parse::<i64>().map(Json::Int).map_err(|_| invalid("bad integer"))
    }

    fn string(&mut self) -> Result<String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return Err(invalid("unterminated string")),
                Some('"') => return Ok(out),
                Some('\\') => match self.bump() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('/') => out.push('/'),
                    Some('b') => out.push('\u{0008}'),
                    Some('f') => out.push('\u{000C}'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('u') => out.push(self.unicode_escape()?),
                    _ => return Err(invalid("bad escape in string")),
                },
                Some(c) => out.push(c),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32> {
        let mut value = 0u32;
        for _ in 0..4 {
            let c = self.bump().ok_or_else(|| invalid("truncated \\u escape"))?;
            let digit = c.to_digit(16).ok_or_else(|| invalid("bad hex in \\u escape"))?;
            value = value * 16 + digit;
        }
        Ok(value)
    }

    fn unicode_escape(&mut self) -> Result<char> {
        let first = self.hex4()?;
        if (0xD800..0xDC00).contains(&first) {
            // High surrogate: a low surrogate must follow.
            if self.bump() != Some('\\') || self.bump() != Some('u') {
                return Err(invalid("unpaired surrogate in \\u escape"));
            }
            let second = self.hex4()?;
            if !(0xDC00..0xE000).contains(&second) {
                return Err(invalid("unpaired surrogate in \\u escape"));
            }
            let cp = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
            char::from_u32(cp).ok_or_else(|| invalid("bad unicode code point"))
        } else {
            char::from_u32(first).ok_or_else(|| invalid("bad unicode code point"))
        }
    }
}

