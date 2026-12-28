//! As much of JSON as reading `cargo metadata` takes.

use std::collections::BTreeMap;

/// A JSON value, read only as deep as `cargo metadata` needs.
#[derive(Debug, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool,
    Number,
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    /// Parses one JSON document, refusing anything trailing it.
    pub(crate) fn parse(text: &str) -> Result<Json, String> {
        let mut reader = Reader {
            bytes: text.as_bytes(),
            at: 0,
        };
        let value = reader.value()?;
        reader.whitespace();
        if reader.at == reader.bytes.len() {
            return Ok(value);
        }
        Err(format!("unexpected text after the document at byte {}", reader.at))
    }
}

/// A cursor over the bytes of one JSON document.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// Reads one value and leaves the cursor after it.
    fn value(&mut self) -> Result<Json, String> {
        self.whitespace();
        match self.peek()? {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => self.string().map(Json::String),
            b't' => self.literal("true", Json::Bool),
            b'f' => self.literal("false", Json::Bool),
            b'n' => self.literal("null", Json::Null),
            b'-' | b'0'..=b'9' => self.number(),
            other => Err(format!("unexpected {:?} at byte {}", other as char, self.at)),
        }
    }

    /// Reads an object into its fields.
    fn object(&mut self) -> Result<Json, String> {
        self.at += 1;
        let mut fields = BTreeMap::new();
        self.whitespace();
        if self.bytes.get(self.at) == Some(&b'}') {
            self.at += 1;
            return Ok(Json::Object(fields));
        }
        loop {
            self.whitespace();
            let key = self.string()?;
            self.whitespace();
            self.expect(b':')?;
            let value = self.value()?;
            fields.insert(key, value);
            self.whitespace();
            match self.peek()? {
                b',' => self.at += 1,
                b'}' => {
                    self.at += 1;
                    return Ok(Json::Object(fields));
                }
                other => return Err(format!("unexpected {:?} at {} in an object", other as char, self.at)),
            }
        }
    }

    /// Reads an array into its values.
    fn array(&mut self) -> Result<Json, String> {
        self.at += 1;
        let mut values = Vec::new();
        self.whitespace();
        if self.bytes.get(self.at) == Some(&b']') {
            self.at += 1;
            return Ok(Json::Array(values));
        }
        loop {
            values.push(self.value()?);
            self.whitespace();
            match self.peek()? {
                b',' => self.at += 1,
                b']' => {
                    self.at += 1;
                    return Ok(Json::Array(values));
                }
                other => return Err(format!("unexpected {:?} at {} in an array", other as char, self.at)),
            }
        }
    }

    /// Reads a quoted string, decoding the escapes JSON defines.
    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut text = Vec::new();
        loop {
            let byte = self.peek()?;
            self.at += 1;
            match byte {
                b'"' => return String::from_utf8(text).map_err(|error| format!("a string is not UTF-8: {error}")),
                b'\\' => {
                    let escape = self.peek()?;
                    self.at += 1;
                    match escape {
                        b'"' | b'\\' | b'/' => text.push(escape),
                        b'b' => text.push(0x08),
                        b'f' => text.push(0x0c),
                        b'n' => text.push(b'\n'),
                        b'r' => text.push(b'\r'),
                        b't' => text.push(b'\t'),
                        b'u' => {
                            let mut encoded = [0; 4];
                            text.extend_from_slice(self.hex4()?.encode_utf8(&mut encoded).as_bytes());
                        }
                        other => return Err(format!("unknown escape \\{} at byte {}", other as char, self.at)),
                    }
                }
                other => text.push(other),
            }
        }
    }

    /// Reads the four hex digits of a \u escape as the character they name.
    fn hex4(&mut self) -> Result<char, String> {
        let mut code = 0;
        for _ in 0..4 {
            let digit = self.peek()?;
            self.at += 1;
            let value = (digit as char)
                .to_digit(16)
                .ok_or_else(|| format!("{:?} where a hex digit belongs", digit as char))?;
            code = code * 16 + value;
        }
        char::from_u32(code).ok_or_else(|| format!("\\u{code:04X} is not a character"))
    }

    /// Reads a number, keeping only that it is well formed.
    fn number(&mut self) -> Result<Json, String> {
        while let Some(&byte) = self.bytes.get(self.at) {
            if !byte.is_ascii_digit() && !matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E') {
                break;
            }
            self.at += 1;
        }
        Ok(Json::Number)
    }

    /// Reads one of the bare words, which must match exactly.
    fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            return Ok(value);
        }
        Err(format!("expected {word} at byte {}", self.at))
    }

    /// The next byte, or an error when the document ended before the value did.
    fn peek(&self) -> Result<u8, String> {
        self.bytes
            .get(self.at)
            .copied()
            .ok_or_else(|| "the document ended early".to_string())
    }

    /// Skips the whitespace JSON allows between values.
    fn whitespace(&mut self) {
        while let Some(&byte) = self.bytes.get(self.at) {
            if !matches!(byte, b' ' | b'\n' | b'\r' | b'\t') {
                break;
            }
            self.at += 1;
        }
    }

    /// Consumes one expected byte.
    fn expect(&mut self, wanted: u8) -> Result<(), String> {
        if self.peek()? == wanted {
            self.at += 1;
            return Ok(());
        }
        Err(format!("expected {:?} at byte {}", wanted as char, self.at))
    }
}
