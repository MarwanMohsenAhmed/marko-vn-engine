//! Minimal JSON for language metadata (floats kept as strings).
//! Interim duplicate of the loader's scene JSON (which also has
//! streaming/skip-field modes); dedupe when loader/converter
//! extraction lands. vn-save's JSON is integer-only, so it
//! cannot parse `font_size_scale: 0.8`.

#[derive(Clone, Debug)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub(crate) fn parse(text: &str) -> Result<Json, String> {
        let mut p = Parser { bytes: text.as_bytes(), text, pos: 0 };
        let v = p.value()?;
        p.ws();
        if p.pos != p.bytes.len() {
            return Err(format!("trailing JSON at {}", p.pos));
        }
        Ok(v)
    }
    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self { Json::Str(s) => Some(s), _ => None }
    }
    pub(crate) fn as_arr(&self) -> &[Json] {
        match self { Json::Arr(a) => a, _ => &[] }
    }
    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self { Json::Bool(b) => Some(*b), _ => None }
    }
}

struct Parser<'a> { text: &'a str, bytes: &'a [u8], pos: usize }

impl Parser<'_> {
    fn ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }
    fn peek(&mut self) -> Result<u8, String> {
        self.ws();
        self.bytes.get(self.pos).copied().ok_or_else(|| "unexpected end of JSON".to_string())
    }
    fn value(&mut self) -> Result<Json, String> {
        match self.peek()? {
            b'{' => {
                self.pos += 1;
                let mut pairs = Vec::new();
                if self.peek()? == b'}' { self.pos += 1; return Ok(Json::Obj(pairs)); }
                loop {
                    let key = match self.value()? {
                        Json::Str(s) => s,
                        _ => return Err("object key not string".into()),
                    };
                    if self.peek()? != b':' { return Err("expected ':' in JSON".into()); }
                    self.pos += 1;
                    let val = self.value()?;
                    pairs.push((key, val));
                    match self.peek()? {
                        b',' => self.pos += 1,
                        b'}' => { self.pos += 1; return Ok(Json::Obj(pairs)); }
                        c => return Err(format!("bad JSON sep {c}")),
                    }
                }
            }
            b'[' => {
                self.pos += 1;
                let mut items = Vec::new();
                if self.peek()? == b']' { self.pos += 1; return Ok(Json::Arr(items)); }
                loop {
                    items.push(self.value()?);
                    match self.peek()? {
                        b',' => self.pos += 1,
                        b']' => { self.pos += 1; return Ok(Json::Arr(items)); }
                        c => return Err(format!("bad JSON sep {c}")),
                    }
                }
            }
            b'"' => Ok(Json::Str(self.string()?)),
            b't' => self.literal("true", Json::Bool(true)),
            b'f' => self.literal("false", Json::Bool(false)),
            b'n' => self.literal("null", Json::Null),
            _ => {
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && matches!(self.bytes[self.pos], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                { self.pos += 1; }
                if start == self.pos { return Err(format!("bad JSON at {}", self.pos)); }
                Ok(Json::Num(String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned()))
            }
        }
    }
    fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.bytes[self.pos..].starts_with(word.as_bytes()) {
            self.pos += word.len();
            Ok(value)
        } else {
            Err(format!("bad JSON literal at {}", self.pos))
        }
    }
    fn string(&mut self) -> Result<String, String> {
        self.pos += 1; // opening quote
        let mut out = String::new();
        loop {
            let b = *self.bytes.get(self.pos).ok_or("unterminated JSON string")?;
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let e = *self.bytes.get(self.pos).ok_or("unterminated JSON escape")?;
                    self.pos += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = |p: usize, bytes: &[u8]| -> Result<u32, String> {
                                std::str::from_utf8(bytes.get(p..p + 4).ok_or("bad \\u escape")?)
                                    .map_err(|_| "bad \\u escape".to_string())
                                    .and_then(|h| u32::from_str_radix(h, 16).map_err(|_| "bad \\u escape".to_string()))
                            };
                            let mut cp = hex(self.pos, self.bytes)?;
                            self.pos += 4;
                            if (0xd800..0xdc00).contains(&cp)
                                && self.bytes.get(self.pos) == Some(&b'\\')
                                && self.bytes.get(self.pos + 1) == Some(&b'u')
                            {
                                let lo = hex(self.pos + 2, self.bytes)?;
                                if (0xdc00..0xe000).contains(&lo) {
                                    cp = 0x10000 + ((cp - 0xd800) << 10) + (lo - 0xdc00);
                                    self.pos += 6;
                                }
                            }
                            out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                        }
                        _ => return Err("bad JSON escape".into()),
                    }
                }
                _ => {
                    // copy whole UTF-8 char
                    let rest = &self.text[self.pos - 1..];
                    let ch = rest.chars().next().ok_or("bad UTF-8 in JSON string")?;
                    out.push(ch);
                    self.pos += ch.len_utf8() - 1;
                }
            }
        }
    }
}
