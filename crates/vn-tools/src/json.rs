//! Strict, span-tracking, hostile-input-safe JSON parser and deterministic JSON writer.
//!
//! Extends the `vn-save` strict JSON precedent for authoring files:
//! - Records byte offsets and 1-based `(line, column)` spans for every JSON value and object key.
//! - Rejects duplicate object keys, trailing data, unescaped control characters, invalid escapes,
//!   lone UTF-16 surrogates, leading zeros, integer overflow, non-finite floats, nesting deeper
//!   than [`MAX_JSON_DEPTH`], and inputs larger than [`MAX_JSON_BYTES`].
//! - Provides exact `i64`/`u64` decoding accepting either exact JSON integers or base-10 decimal
//!   strings (preventing IEEE-754 precision loss for integers above `2^53`).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::diagnostic::{code, Diagnostic, Diagnostics};

/// Maximum permitted JSON input size in bytes (16 MiB).
pub const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;

/// Maximum permitted JSON container nesting depth (`{` and `[`).
pub const MAX_JSON_DEPTH: usize = 64;

/// 1-based source location inside a project file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SourcePos {
    /// 1-based line number (`0` if synthetic/unavailable).
    pub line: usize,
    /// 1-based Unicode scalar column number (`0` if synthetic/unavailable).
    pub column: usize,
}

impl SourcePos {
    /// Synthetic zero location used when no source span exists.
    pub const ZERO: Self = Self { line: 0, column: 0 };
}

/// Source file location pairing a project-relative file path with a 1-based [`SourcePos`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SourceLoc {
    /// Project-relative forward-slash file path.
    pub file: String,
    /// 1-based line and column.
    pub pos: SourcePos,
    /// JSON-style content path.
    pub path: String,
}

impl SourceLoc {
    /// Creates a new [`SourceLoc`].
    #[must_use]
    pub fn new(file: impl Into<String>, pos: SourcePos, path: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            pos,
            path: path.into(),
        }
    }
}

/// Precomputed byte-offset-to-line/column table for a UTF-8 source file.
#[derive(Debug, Clone)]
pub struct LineMap {
    line_starts: Vec<usize>,
}

impl LineMap {
    /// Builds a line-start index for `source`.
    #[must_use]
    pub fn new(source: &str) -> Self {
        let mut line_starts = vec![0];
        for (idx, b) in source.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        Self { line_starts }
    }

    /// Resolves a byte offset inside `source` into a 1-based `(line, column)` [`SourcePos`].
    #[must_use]
    pub fn position(&self, source: &str, byte_offset: usize) -> SourcePos {
        let clamped = byte_offset.min(source.len());
        let line_idx = match self.line_starts.binary_search(&clamped) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let line_start = self.line_starts[line_idx];
        // Clamp to a valid char boundary defensively.
        let mut end = clamped;
        while end > line_start && !source.is_char_boundary(end) {
            end -= 1;
        }
        let col = source[line_start..end].chars().count() + 1;
        SourcePos {
            line: line_idx + 1,
            column: col,
        }
    }
}

/// Parsed JSON number preserving exact `i64`, `u64`, or finite `f64` representation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JsonNumber {
    /// Exact signed 64-bit integer (`i64::MIN..=i64::MAX`).
    Int(i64),
    /// Exact unsigned 64-bit integer strictly greater than `i64::MAX` (`<= u64::MAX`).
    UInt(u64),
    /// Finite IEEE-754 floating-point number (contains `.` or exponent).
    Float(f64),
}

/// A JSON value without its span wrapper.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    /// JSON `null`.
    Null,
    /// JSON `true` or `false`.
    Bool(bool),
    /// Strictly parsed JSON number.
    Number(JsonNumber),
    /// Decoded UTF-8 JSON string.
    Str(String),
    /// Ordered JSON array.
    Array(Vec<SpannedJson>),
    /// JSON object with unique keys stored in deterministic `BTreeMap` order.
    Object(BTreeMap<String, SpannedEntry>),
}

impl JsonValue {
    /// Returns a static JSON type name for schema diagnostics.
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "bool",
            Self::Number(JsonNumber::Int(_) | JsonNumber::UInt(_)) => "integer",
            Self::Number(JsonNumber::Float(_)) => "float",
            Self::Str(_) => "string",
            Self::Array(_) => "array",
            Self::Object(_) => "object",
        }
    }
}

/// A JSON object entry carrying both the key's source position and its spanned value.
#[derive(Debug, Clone, PartialEq)]
pub struct SpannedEntry {
    /// 1-based start position of the key token.
    pub key_pos: SourcePos,
    /// Spanned field value.
    pub value: SpannedJson,
}

/// A JSON value annotated with its 1-based start [`SourcePos`].
#[derive(Debug, Clone, PartialEq)]
pub struct SpannedJson {
    /// 1-based start position of this value in the source file.
    pub pos: SourcePos,
    /// Parsed JSON value.
    pub value: JsonValue,
}

impl SpannedJson {
    /// Returns the object map if this value is a [`JsonValue::Object`].
    #[must_use]
    pub fn as_object(&self) -> Option<&BTreeMap<String, SpannedEntry>> {
        match &self.value {
            JsonValue::Object(m) => Some(m),
            _ => None,
        }
    }

    /// Returns the array slice if this value is a [`JsonValue::Array`].
    #[must_use]
    pub fn as_array(&self) -> Option<&[SpannedJson]> {
        match &self.value {
            JsonValue::Array(a) => Some(a),
            _ => None,
        }
    }

    /// Returns the string slice if this value is a [`JsonValue::Str`].
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match &self.value {
            JsonValue::Str(s) => Some(s),
            _ => None,
        }
    }

    /// Returns the boolean if this value is a [`JsonValue::Bool`].
    #[must_use]
    pub const fn as_bool(&self) -> Option<bool> {
        match &self.value {
            JsonValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Decodes an exact `i64` from either a JSON integer or an exact base-10 decimal string.
    pub fn decode_i64(&self) -> Result<i64, String> {
        match &self.value {
            JsonValue::Number(JsonNumber::Int(v)) => Ok(*v),
            JsonValue::Number(JsonNumber::UInt(v)) => {
                Err(format!("integer {v} exceeds i64::MAX ({})", i64::MAX))
            }
            JsonValue::Number(JsonNumber::Float(_)) => {
                Err("expected exact integer or decimal string, found float".to_string())
            }
            JsonValue::Str(s) => parse_exact_decimal_i64(s),
            other => Err(format!(
                "expected exact integer or decimal string, found {}",
                other.type_name()
            )),
        }
    }

    /// Decodes an exact `u64` from a non-negative JSON integer or exact base-10 decimal string.
    pub fn decode_u64(&self) -> Result<u64, String> {
        match &self.value {
            JsonValue::Number(JsonNumber::Int(v)) => {
                u64::try_from(*v).map_err(|_| format!("expected non-negative u64, got {v}"))
            }
            JsonValue::Number(JsonNumber::UInt(v)) => Ok(*v),
            JsonValue::Number(JsonNumber::Float(_)) => Err(
                "expected exact non-negative integer or decimal string, found float".to_string(),
            ),
            JsonValue::Str(s) => parse_exact_decimal_u64(s),
            other => Err(format!(
                "expected exact non-negative integer or decimal string, found {}",
                other.type_name()
            )),
        }
    }

    /// Decodes an exact `u64` accepting decimal integers, decimal strings, or `"0x..."` hex strings
    /// (used for pinned 64-bit hashes in playthrough scripts).
    pub fn decode_u64_or_hex(&self) -> Result<u64, String> {
        if let JsonValue::Str(s) = &self.value {
            if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                if hex.is_empty() || hex.len() > 16 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(format!("invalid hex u64 string `{s}`"));
                }
                return u64::from_str_radix(hex, 16)
                    .map_err(|_| format!("invalid hex u64 string `{s}`"));
            }
        }
        self.decode_u64()
    }

    /// Decodes an exact `u32`.
    pub fn decode_u32(&self) -> Result<u32, String> {
        let v = self.decode_u64()?;
        u32::try_from(v).map_err(|_| format!("integer {v} exceeds u32::MAX ({})", u32::MAX))
    }

    /// Decodes an exact `u16`.
    pub fn decode_u16(&self) -> Result<u16, String> {
        let v = self.decode_u64()?;
        u16::try_from(v).map_err(|_| format!("integer {v} exceeds u16::MAX ({})", u16::MAX))
    }

    /// Decodes an exact `i32`.
    pub fn decode_i32(&self) -> Result<i32, String> {
        let v = self.decode_i64()?;
        i32::try_from(v).map_err(|_| format!("integer {v} is outside i32 range"))
    }
}

fn parse_exact_decimal_i64(s: &str) -> Result<i64, String> {
    if s.is_empty() {
        return Err("empty decimal string for i64".to_string());
    }
    let digits = s.strip_prefix('-').unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid base-10 i64 string `{s}`"));
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return Err(format!(
            "leading zeros are not permitted in i64 string `{s}`"
        ));
    }
    if s == "-0" {
        return Err("negative zero `-0` is not permitted in i64 string".to_string());
    }
    s.parse::<i64>()
        .map_err(|_| format!("decimal string `{s}` overflows i64"))
}

fn parse_exact_decimal_u64(s: &str) -> Result<u64, String> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid base-10 u64 string `{s}`"));
    }
    if s.len() > 1 && s.starts_with('0') {
        return Err(format!(
            "leading zeros are not permitted in u64 string `{s}`"
        ));
    }
    s.parse::<u64>()
        .map_err(|_| format!("decimal string `{s}` overflows u64"))
}

/// Checks that every key in `obj` is in `allowed`; emits [`code::SCHEMA_UNKNOWN_FIELD`] for each
/// unrecognized key at its exact source position.
pub fn check_known_fields(
    obj: &BTreeMap<String, SpannedEntry>,
    allowed: &[&str],
    file: &str,
    path: &str,
    diags: &mut Diagnostics,
) {
    for (k, entry) in obj {
        if !allowed.contains(&k.as_str()) {
            let field_path = if path.is_empty() {
                k.clone()
            } else {
                format!("{path}.{k}")
            };
            diags.push(Diagnostic::error(
                code::SCHEMA_UNKNOWN_FIELD,
                file,
                entry.key_pos.line,
                entry.key_pos.column,
                field_path,
                format!("unknown field `{k}`"),
            ));
        }
    }
}

/// Parses raw bytes as strict UTF-8 JSON with size limit, depth limit, duplicate-key rejection,
/// and exact 1-based line/column spans.
pub fn parse_json_bytes(file: &str, raw: &[u8]) -> Result<SpannedJson, Diagnostic> {
    if raw.len() > MAX_JSON_BYTES {
        return Err(Diagnostic::error(
            code::JSON_SIZE_LIMIT,
            file,
            1,
            1,
            "$",
            format!(
                "file size {} bytes exceeds maximum JSON limit of {} bytes",
                raw.len(),
                MAX_JSON_BYTES
            ),
        ));
    }
    let input = std::str::from_utf8(raw).map_err(|e| {
        let valid_prefix = &raw[..e.valid_up_to()];
        let line = valid_prefix.iter().filter(|&&b| b == b'\n').count() + 1;
        Diagnostic::error(
            code::JSON_INVALID_UTF8,
            file,
            line,
            1,
            "$",
            format!(
                "file is not valid UTF-8 at byte offset {}: {e}",
                e.valid_up_to()
            ),
        )
    })?;
    parse_json_str(file, input)
}

/// Parses a UTF-8 string as strict JSON with span tracking.
pub fn parse_json_str(file: &str, input: &str) -> Result<SpannedJson, Diagnostic> {
    if input.len() > MAX_JSON_BYTES {
        return Err(Diagnostic::error(
            code::JSON_SIZE_LIMIT,
            file,
            1,
            1,
            "$",
            format!(
                "input size {} bytes exceeds maximum JSON limit of {} bytes",
                input.len(),
                MAX_JSON_BYTES
            ),
        ));
    }
    let line_map = LineMap::new(input);
    let mut parser = Parser {
        file,
        input,
        bytes: input.as_bytes(),
        line_map: &line_map,
        pos: 0,
        depth: 0,
    };
    parser.skip_ws();
    let value = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos < parser.bytes.len() {
        return Err(parser.err(
            parser.pos,
            code::JSON_SYNTAX,
            "trailing data after top-level JSON value",
        ));
    }
    Ok(value)
}

struct Parser<'a> {
    file: &'a str,
    input: &'a str,
    bytes: &'a [u8],
    line_map: &'a LineMap,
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

    fn source_pos(&self, offset: usize) -> SourcePos {
        self.line_map.position(self.input, offset)
    }

    fn err(&self, offset: usize, err_code: &str, message: impl Into<String>) -> Diagnostic {
        let p = self.source_pos(offset);
        Diagnostic::error(err_code, self.file, p.line, p.column, "$", message)
    }

    fn parse_value(&mut self) -> Result<SpannedJson, Diagnostic> {
        let start = self.pos;
        let pos = self.source_pos(start);
        let Some(b) = self.peek() else {
            return Err(self.err(start, code::JSON_SYNTAX, "unexpected end of JSON input"));
        };
        let value = match b {
            b'n' => self.parse_literal(b"null", JsonValue::Null)?,
            b't' => self.parse_literal(b"true", JsonValue::Bool(true))?,
            b'f' => self.parse_literal(b"false", JsonValue::Bool(false))?,
            b'"' => JsonValue::Str(self.parse_string()?),
            b'[' => self.parse_array()?,
            b'{' => self.parse_object()?,
            b'-' | b'0'..=b'9' => JsonValue::Number(self.parse_number()?),
            other => {
                return Err(self.err(
                    start,
                    code::JSON_SYNTAX,
                    format!("unexpected byte 0x{other:02x}"),
                ));
            }
        };
        Ok(SpannedJson { pos, value })
    }

    fn parse_literal(
        &mut self,
        expected: &[u8],
        value: JsonValue,
    ) -> Result<JsonValue, Diagnostic> {
        let start = self.pos;
        if self.bytes.len().saturating_sub(self.pos) < expected.len() {
            return Err(self.err(start, code::JSON_SYNTAX, "unexpected end of JSON literal"));
        }
        if &self.bytes[self.pos..self.pos + expected.len()] != expected {
            return Err(self.err(start, code::JSON_SYNTAX, "invalid JSON literal"));
        }
        self.pos += expected.len();
        Ok(value)
    }

    fn parse_array(&mut self) -> Result<JsonValue, Diagnostic> {
        let open = self.pos;
        self.depth += 1;
        if self.depth > MAX_JSON_DEPTH {
            return Err(self.err(
                open,
                code::JSON_DEPTH_LIMIT,
                format!("JSON nesting depth exceeded maximum limit of {MAX_JSON_DEPTH}"),
            ));
        }
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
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
                    return Err(self.err(
                        self.pos,
                        code::JSON_SYNTAX,
                        format!("expected `,` or `]` in array, found byte 0x{other:02x}"),
                    ));
                }
                None => {
                    return Err(self.err(
                        self.pos,
                        code::JSON_SYNTAX,
                        "unexpected end of JSON array",
                    ));
                }
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, Diagnostic> {
        let open = self.pos;
        self.depth += 1;
        if self.depth > MAX_JSON_DEPTH {
            return Err(self.err(
                open,
                code::JSON_DEPTH_LIMIT,
                format!("JSON nesting depth exceeded maximum limit of {MAX_JSON_DEPTH}"),
            ));
        }
        self.pos += 1;
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            let key_offset = self.pos;
            if self.peek() != Some(b'"') {
                return Err(self.err(
                    key_offset,
                    code::JSON_SYNTAX,
                    "expected string key in JSON object",
                ));
            }
            let key_pos = self.source_pos(key_offset);
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(self.err(
                    self.pos,
                    code::JSON_SYNTAX,
                    "expected `:` after JSON object key",
                ));
            }
            self.pos += 1;
            self.skip_ws();
            let value = self.parse_value()?;
            if map.contains_key(&key) {
                return Err(self.err(
                    key_offset,
                    code::JSON_DUPLICATE_KEY,
                    format!("duplicate JSON object key `{key}`"),
                ));
            }
            map.insert(key, SpannedEntry { key_pos, value });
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
                    return Err(self.err(
                        self.pos,
                        code::JSON_SYNTAX,
                        format!("expected `,` or `}}` in object, found byte 0x{other:02x}"),
                    ));
                }
                None => {
                    return Err(self.err(
                        self.pos,
                        code::JSON_SYNTAX,
                        "unexpected end of JSON object",
                    ));
                }
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, Diagnostic> {
        let open_quote = self.pos;
        self.pos += 1;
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
                    let esc_offset = self.pos;
                    self.pos += 1;
                    let Some(esc) = self.peek() else {
                        return Err(self.err(
                            esc_offset,
                            code::JSON_SYNTAX,
                            "unterminated escape sequence in JSON string",
                        ));
                    };
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code_unit = self.parse_hex4(esc_offset)?;
                            if (0xD800..=0xDBFF).contains(&code_unit) {
                                // High surrogate must be followed by \uXXXX low surrogate.
                                if self.bytes.len().saturating_sub(self.pos) < 6
                                    || self.bytes[self.pos] != b'\\'
                                    || self.bytes[self.pos + 1] != b'u'
                                {
                                    return Err(self.err(
                                        esc_offset,
                                        code::JSON_SYNTAX,
                                        "lone UTF-16 high surrogate in JSON string",
                                    ));
                                }
                                let low_offset = self.pos;
                                self.pos += 2;
                                let low = self.parse_hex4(low_offset)?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err(self.err(
                                        low_offset,
                                        code::JSON_SYNTAX,
                                        "invalid UTF-16 low surrogate following high surrogate",
                                    ));
                                }
                                let cp = 0x10000
                                    + (((u32::from(code_unit) - 0xD800) << 10)
                                        | (u32::from(low) - 0xDC00));
                                let ch = char::from_u32(cp).ok_or_else(|| {
                                    self.err(
                                        esc_offset,
                                        code::JSON_SYNTAX,
                                        "invalid Unicode scalar value from surrogate pair",
                                    )
                                })?;
                                out.push(ch);
                            } else if (0xDC00..=0xDFFF).contains(&code_unit) {
                                return Err(self.err(
                                    esc_offset,
                                    code::JSON_SYNTAX,
                                    "lone UTF-16 low surrogate in JSON string",
                                ));
                            } else {
                                let ch = char::from_u32(u32::from(code_unit)).ok_or_else(|| {
                                    self.err(
                                        esc_offset,
                                        code::JSON_SYNTAX,
                                        "invalid Unicode escape",
                                    )
                                })?;
                                out.push(ch);
                            }
                        }
                        other => {
                            return Err(self.err(
                                esc_offset,
                                code::JSON_SYNTAX,
                                format!("invalid JSON string escape `\\{}`", other as char),
                            ));
                        }
                    }
                    chunk_start = self.pos;
                }
                0x00..=0x1F => {
                    return Err(self.err(
                        self.pos,
                        code::JSON_SYNTAX,
                        format!("unescaped control character 0x{b:02x} in JSON string"),
                    ));
                }
                _ => {
                    self.pos += 1;
                }
            }
        }

        Err(self.err(open_quote, code::JSON_SYNTAX, "unterminated JSON string"))
    }

    fn parse_hex4(&mut self, esc_offset: usize) -> Result<u16, Diagnostic> {
        if self.bytes.len().saturating_sub(self.pos) < 4 {
            return Err(self.err(
                esc_offset,
                code::JSON_SYNTAX,
                "truncated \\uXXXX escape in JSON string",
            ));
        }
        let mut value = 0u16;
        for _ in 0..4 {
            let b = self.bytes[self.pos];
            self.pos += 1;
            let digit = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a') + 10,
                b'A'..=b'F' => u16::from(b - b'A') + 10,
                _ => {
                    return Err(self.err(
                        esc_offset,
                        code::JSON_SYNTAX,
                        "invalid hex digit in \\uXXXX escape",
                    ));
                }
            };
            value = (value << 4) | digit;
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<JsonNumber, Diagnostic> {
        let start = self.pos;
        let negative = if self.peek() == Some(b'-') {
            self.pos += 1;
            true
        } else {
            false
        };

        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(self.err(
                        start,
                        code::JSON_NUMBER_INVALID,
                        "leading zeros are not permitted in JSON numbers",
                    ));
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => {
                return Err(self.err(start, code::JSON_NUMBER_INVALID, "invalid JSON number"));
            }
        }

        let mut is_float = false;
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err(
                    start,
                    code::JSON_NUMBER_INVALID,
                    "expected digit after decimal point",
                ));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }

        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err(
                    start,
                    code::JSON_NUMBER_INVALID,
                    "expected digit in exponent",
                ));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }

        let slice = &self.input[start..self.pos];
        if is_float {
            let f: f64 = slice.parse().map_err(|_| {
                self.err(
                    start,
                    code::JSON_NUMBER_INVALID,
                    format!("invalid floating-point number `{slice}`"),
                )
            })?;
            if !f.is_finite() {
                return Err(self.err(
                    start,
                    code::JSON_NUMBER_INVALID,
                    format!("non-finite floating-point number `{slice}`"),
                ));
            }
            Ok(JsonNumber::Float(if f == 0.0 { 0.0 } else { f }))
        } else if negative {
            let v: i64 = slice.parse().map_err(|_| {
                self.err(
                    start,
                    code::JSON_NUMBER_INVALID,
                    format!("integer `{slice}` overflows i64"),
                )
            })?;
            Ok(JsonNumber::Int(v))
        } else if let Ok(v) = slice.parse::<i64>() {
            Ok(JsonNumber::Int(v))
        } else {
            let v: u64 = slice.parse().map_err(|_| {
                self.err(
                    start,
                    code::JSON_NUMBER_INVALID,
                    format!("integer `{slice}` overflows u64"),
                )
            })?;
            Ok(JsonNumber::UInt(v))
        }
    }
}

/// Appends a strictly escaped RFC 8259 JSON string literal (including quotes) to `out`.
pub fn write_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Formats a 64-bit hash as a fixed-width lowercase `"0x0123456789abcdef"` JSON string.
pub fn write_json_hash(out: &mut String, hash: u64) {
    let _ = write!(out, "\"0x{hash:016x}\"");
}
