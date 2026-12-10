//! Minimal JSON for the canonical JSONL lines. Only the shapes this crate
//! writes are accepted on read: one flat object per line whose values are
//! strings, integers, null or arrays of strings.

use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Null,
    Int(i64),
    Str(String),
    List(Vec<String>),
}

pub(crate) fn quote(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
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

/// Render an object with keys in the given order.
pub(crate) fn object(fields: &[(&str, Value)]) -> String {
    let mut out = String::from("{");
    for (i, (key, value)) in fields.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        quote(&mut out, key);
        out.push(':');
        match value {
            Value::Null => out.push_str("null"),
            Value::Int(n) => {
                let _ = write!(out, "{n}");
            }
            Value::Str(s) => quote(&mut out, s),
            Value::List(items) => {
                out.push('[');
                for (j, item) in items.iter().enumerate() {
                    if j > 0 {
                        out.push(',');
                    }
                    quote(&mut out, item);
                }
                out.push(']');
            }
        }
    }
    out.push('}');
    out
}

struct Parser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while matches!(self.chars.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.chars.next();
        }
    }

    fn expect(&mut self, c: char) -> Option<()> {
        self.ws();
        (self.chars.next()? == c).then_some(())
    }

    fn string(&mut self) -> Option<String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            match self.chars.next()? {
                '"' => return Some(out),
                '\\' => match self.chars.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'u' => {
                        let high = self.hex4()?;
                        let code = if (0xd800..0xdc00).contains(&high) {
                            if self.chars.next()? != '\\' || self.chars.next()? != 'u' {
                                return None;
                            }
                            let low = self.hex4()?;
                            if !(0xdc00..0xe000).contains(&low) {
                                return None;
                            }
                            0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00)
                        } else {
                            high
                        };
                        out.push(char::from_u32(code)?);
                    }
                    _ => return None,
                },
                c if (c as u32) < 0x20 => return None,
                c => out.push(c),
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let mut n = 0;
        for _ in 0..4 {
            n = n * 16 + self.chars.next()?.to_digit(16)?;
        }
        Some(n)
    }

    fn value(&mut self) -> Option<Value> {
        self.ws();
        match *self.chars.peek()? {
            '"' => self.string().map(Value::Str),
            'n' => {
                for c in "null".chars() {
                    (self.chars.next()? == c).then_some(())?;
                }
                Some(Value::Null)
            }
            '[' => {
                self.chars.next();
                let mut items = Vec::new();
                self.ws();
                if self.chars.peek() == Some(&']') {
                    self.chars.next();
                    return Some(Value::List(items));
                }
                loop {
                    items.push(self.string()?);
                    self.ws();
                    match self.chars.next()? {
                        ',' => {}
                        ']' => return Some(Value::List(items)),
                        _ => return None,
                    }
                }
            }
            c if c == '-' || c.is_ascii_digit() => {
                let mut digits = String::new();
                while let Some(&c) = self.chars.peek() {
                    if c == '-' || c.is_ascii_digit() {
                        digits.push(c);
                        self.chars.next();
                    } else {
                        break;
                    }
                }
                digits.parse().ok().map(Value::Int)
            }
            _ => None,
        }
    }
}

/// Parse one flat object; duplicate keys are rejected.
pub(crate) fn parse_object(line: &str) -> Option<Vec<(String, Value)>> {
    let mut p = Parser {
        chars: line.chars().peekable(),
    };
    p.expect('{')?;
    let mut fields: Vec<(String, Value)> = Vec::new();
    p.ws();
    if p.chars.peek() == Some(&'}') {
        p.chars.next();
    } else {
        loop {
            let key = p.string()?;
            p.expect(':')?;
            let value = p.value()?;
            if fields.iter().any(|(k, _)| *k == key) {
                return None;
            }
            fields.push((key, value));
            p.ws();
            match p.chars.next()? {
                ',' => {}
                '}' => break,
                _ => return None,
            }
        }
    }
    p.ws();
    p.chars.next().is_none().then_some(fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let text = "שָׁלוֹם \"src/main.rs\"\n\t\\ \u{1} 😀";
        let line = object(&[
            ("a", Value::Str(text.into())),
            ("b", Value::Int(-7)),
            ("c", Value::Null),
            ("d", Value::List(vec!["x".into(), "י".into()])),
        ]);
        let parsed = parse_object(&line).unwrap();
        assert_eq!(parsed[0].1, Value::Str(text.into()));
        assert_eq!(parsed[1].1, Value::Int(-7));
        assert_eq!(parsed[2].1, Value::Null);
        assert_eq!(parsed[3].1, Value::List(vec!["x".into(), "י".into()]));
        assert!(parse_object("{\"a\":1,\"a\":2}").is_none());
        assert!(parse_object("{\"a\":1} x").is_none());
        assert_eq!(
            parse_object("{\"s\":\"\\ud83d\\ude00\"}").unwrap()[0].1,
            Value::Str("😀".into())
        );
    }
}
