//! JSON values at the KCP wire boundary.

use std::collections::BTreeMap;
use std::fmt::Write;

pub type Object = BTreeMap<String, Value>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Value>),
    Object(Object),
}

impl Value {
    pub fn parse(input: &str) -> Result<Self, String> {
        let mut parser = Parser { rest: input };
        let value = parser.value(0)?;
        if !parser.rest.trim_start_matches(is_space).is_empty() {
            return Err("trailing JSON input".into());
        }
        Ok(value)
    }

    pub fn as_object(&self) -> Result<&Object, String> {
        match self {
            Self::Object(object) => Ok(object),
            _ => Err("expected object".into()),
        }
    }

    pub fn to_json(&self) -> String {
        let mut output = String::new();
        self.write_json(&mut output);
        output
    }

    fn write_json(&self, output: &mut String) {
        match self {
            Self::Null => output.push_str("null"),
            Self::Bool(value) => output.push_str(if *value { "true" } else { "false" }),
            Self::Number(value) => output.push_str(value),
            Self::String(value) => write_string(value, output),
            Self::Array(values) => {
                output.push('[');
                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        output.push(',');
                    }
                    value.write_json(output);
                }
                output.push(']');
            }
            Self::Object(fields) => {
                output.push('{');
                for (index, (key, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        output.push(',');
                    }
                    write_string(key, output);
                    output.push(':');
                    value.write_json(output);
                }
                output.push('}');
            }
        }
    }
}

fn write_string(value: &str, output: &mut String) {
    output.push('"');
    for character in value.chars() {
        match character {
            '"' | '\\' => {
                output.push('\\');
                output.push(character);
            }
            '\u{0}'..='\u{1f}' => write!(output, "\\u{:04x}", u32::from(character)).unwrap(),
            _ => output.push(character),
        }
    }
    output.push('"');
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\n' | '\r' | '\t')
}

struct Parser<'a> {
    rest: &'a str,
}

impl Parser<'_> {
    fn take(&mut self, prefix: &str) -> bool {
        self.rest = self.rest.trim_start_matches(is_space);
        if let Some(rest) = self.rest.strip_prefix(prefix) {
            self.rest = rest;
            return true;
        }
        false
    }

    fn next_char(&mut self) -> Result<char, String> {
        let character = self.rest.chars().next().ok_or("unexpected end of JSON")?;
        self.rest = &self.rest[character.len_utf8()..];
        Ok(character)
    }

    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth >= 128 {
            return Err("JSON nesting limit exceeded".into());
        }
        if self.take("{") {
            let mut fields = Object::new();
            if !self.take("}") {
                loop {
                    if !self.take("\"") {
                        return Err("expected object key".into());
                    }
                    let key = self.string()?;
                    if !self.take(":") {
                        return Err("expected colon".into());
                    }
                    if fields.insert(key, self.value(depth + 1)?).is_some() {
                        return Err("duplicate object key".into());
                    }
                    if self.take("}") {
                        break;
                    }
                    if !self.take(",") {
                        return Err("expected comma".into());
                    }
                }
            }
            Ok(Value::Object(fields))
        } else if self.take("[") {
            let mut values = Vec::new();
            if !self.take("]") {
                loop {
                    values.push(self.value(depth + 1)?);
                    if self.take("]") {
                        break;
                    }
                    if !self.take(",") {
                        return Err("expected comma".into());
                    }
                }
            }
            Ok(Value::Array(values))
        } else if self.take("\"") {
            Ok(Value::String(self.string()?))
        } else if self.take("true") {
            Ok(Value::Bool(true))
        } else if self.take("false") {
            Ok(Value::Bool(false))
        } else if self.take("null") {
            Ok(Value::Null)
        } else {
            self.number()
        }
    }

    fn string(&mut self) -> Result<String, String> {
        let mut output = String::new();
        loop {
            let character = match self.next_char()? {
                '"' => return Ok(output),
                '\u{0}'..='\u{1f}' => return Err("unescaped control character".into()),
                '\\' => match self.next_char()? {
                    escaped @ ('"' | '/' | '\\') => escaped,
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'u' => self.unicode_escape()?,
                    _ => return Err("invalid escape".into()),
                },
                character => character,
            };
            output.push(character);
        }
    }

    fn unicode_escape(&mut self) -> Result<char, String> {
        let first = u32::from(self.hex_quad()?);
        let point = if (0xd800..=0xdbff).contains(&first) {
            if self.next_char()? != '\\' || self.next_char()? != 'u' {
                return Err("missing low surrogate".into());
            }
            let low = u32::from(self.hex_quad()?);
            if !(0xdc00..=0xdfff).contains(&low) {
                return Err("invalid low surrogate".into());
            }
            0x10000 + ((first - 0xd800) << 10) + (low - 0xdc00)
        } else {
            first
        };
        char::from_u32(point).ok_or_else(|| "invalid Unicode escape".into())
    }

    fn hex_quad(&mut self) -> Result<u16, String> {
        let hex = self.rest.get(..4).ok_or("incomplete Unicode escape")?;
        if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("invalid Unicode escape".into());
        }
        self.rest = &self.rest[4..];
        u16::from_str_radix(hex, 16).map_err(|error| error.to_string())
    }

    fn number(&mut self) -> Result<Value, String> {
        let bytes = self.rest.as_bytes();
        let mut end = usize::from(bytes.first() == Some(&b'-'));
        if bytes.get(end) == Some(&b'0') {
            end += 1;
        } else {
            end = digits(bytes, end)?;
        }
        if bytes.get(end) == Some(&b'.') {
            end = digits(bytes, end + 1)?;
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            end += 1;
            if matches!(bytes.get(end), Some(b'+' | b'-')) {
                end += 1;
            }
            end = digits(bytes, end)?;
        }
        let (number, rest) = self.rest.split_at(end);
        self.rest = rest;
        Ok(Value::Number(number.into()))
    }
}

fn digits(bytes: &[u8], start: usize) -> Result<usize, String> {
    let count = bytes[start..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if count == 0 {
        return Err("expected JSON digit".into());
    }
    Ok(start + count)
}

pub trait Wire: Sized {
    fn decode(value: &Value) -> Result<Self, String>;
    fn encode(&self) -> Value;
}

pub(crate) fn required<T: Wire>(object: &Object, key: &str) -> Result<T, String> {
    optional(object, key)?.ok_or_else(|| format!("missing {key}"))
}

pub(crate) fn optional<T: Wire>(object: &Object, key: &str) -> Result<Option<T>, String> {
    object
        .get(key)
        .map(|value| T::decode(value).map_err(|error| format!("{key}: {error}")))
        .transpose()
}

macro_rules! scalar {
    ($type:ty, $variant:ident) => {
        impl Wire for $type {
            fn decode(value: &Value) -> Result<Self, String> {
                match value {
                    Value::$variant(value) => Ok(value.clone()),
                    _ => Err(concat!("expected ", stringify!($variant)).into()),
                }
            }

            fn encode(&self) -> Value {
                Value::$variant(self.clone())
            }
        }
    };
}

scalar!(String, String);
scalar!(Object, Object);
scalar!(bool, Bool);

const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

fn safe_integer(number: &str) -> Option<i64> {
    let negative = number.starts_with('-');
    let unsigned = number.strip_prefix('-').unwrap_or(number);
    let exponent = unsigned.split_once(['e', 'E']);
    let (significand, exponent) = match exponent {
        Some((significand, exponent)) => (significand, exponent.parse::<i64>().ok()?),
        None => (unsigned, 0),
    };
    let (whole, fraction) = significand.split_once('.').unwrap_or((significand, ""));
    let digits = format!("{whole}{fraction}");
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some(0);
    }
    let significant = digits.trim_end_matches('0');
    let trailing = i64::try_from(digits.len() - significant.len()).ok()?;
    let fraction = i64::try_from(fraction.len()).ok()?;
    let decimal_shift = exponent.checked_sub(fraction)?.checked_add(trailing)?;
    let zeros = u32::try_from(decimal_shift).ok()?;
    let magnitude = significant
        .parse::<i64>()
        .ok()?
        .checked_mul(10_i64.checked_pow(zeros)?)?;
    if magnitude > MAX_SAFE_INTEGER {
        return None;
    }
    Some(if negative { -magnitude } else { magnitude })
}

macro_rules! integer {
    ($type:ty) => {
        impl Wire for $type {
            fn decode(value: &Value) -> Result<Self, String> {
                if let Value::Number(number) = value {
                    if let Some(integer) = safe_integer(number) {
                        if let Ok(integer) = <$type>::try_from(i128::from(integer)) {
                            return Ok(integer);
                        }
                    }
                }
                Err("expected safe integer".into())
            }

            fn encode(&self) -> Value {
                Value::Number(self.to_string())
            }
        }
    };
}

integer!(u64);
integer!(i64);

impl<T: Wire> Wire for Vec<T> {
    fn decode(value: &Value) -> Result<Self, String> {
        match value {
            Value::Array(values) => values.iter().map(T::decode).collect(),
            _ => Err("expected array".into()),
        }
    }

    fn encode(&self) -> Value {
        Value::Array(self.iter().map(Wire::encode).collect())
    }
}
