//! Purpose:
//! Parses `<?php return <literal>;` and writes the value as `serialize()` text.
//!
//! Called from:
//! - `crate::read()`.
//!
//! Key details:
//! - Literals are null, booleans, numbers, strings without interpolation, their concatenation,
//!   unary minus, a difference of ints, the engine's number constants and arrays. What a program
//!   writes with its own calls and objects is read by `crate::deferred` instead. Every refusal is `None`: whatever php might answer differently
//!   (a deprecation, a float formatted into a string) is refused rather than guessed.

use crate::deferred::{Deferred, Rules};

/// Arrays nested deeper than this are refused.
const MAX_DEPTH: usize = 128;

/// One scalar literal, as `crate::read_scalar()` answers it.
#[derive(Debug, PartialEq)]
pub enum Scalar {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    /// The bytes of the string, escapes resolved.
    Str(Vec<u8>),
}

/// One literal value.
pub(crate) enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(Vec<u8>),
    Array(Array),
    /// A value the program makes once it has read the file; only under `Rules`.
    Deferred(Box<Deferred>),
}

/// An insertion-ordered PHP array under construction.
#[derive(Default)]
pub(crate) struct Array {
    pub(crate) entries: Vec<(Key, Value)>,
    slots: std::collections::HashMap<Key, usize>,
    next: Option<i64>,
}

/// A normalised array key.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Int(i64),
    Str(Vec<u8>),
}

impl Array {
    /// Stores `value` under `key`: a repeated key keeps its place and takes the last value.
    pub(crate) fn set(&mut self, key: Key, value: Value) {
        if let Key::Int(index) = key {
            let after = index.saturating_add(1);
            self.next = Some(self.next.map_or(after, |next| next.max(after)));
        }
        match self.slots.get(&key) {
            Some(&slot) => self.entries[slot].1 = value,
            None => {
                self.slots.insert(key.clone(), self.entries.len());
                self.entries.push((key, value));
            }
        }
    }

    /// Appends under the next free index; `None` when php would raise because there is none.
    fn push(&mut self, value: Value) -> Option<()> {
        let index = self.next.unwrap_or(0);
        if self.slots.contains_key(&Key::Int(index)) {
            return None;
        }
        self.set(Key::Int(index), value);
        Some(())
    }
}

/// php's array key for a literal; `None` where php would raise or deprecate.
fn key_of(value: Value) -> Option<Key> {
    Some(match value {
        Value::Null => return None,
        Value::Bool(flag) => Key::Int(flag.into()),
        Value::Int(int) => Key::Int(int),
        Value::Float(float) => {
            if float.fract() != 0.0 || !(-9.2e18..9.2e18).contains(&float) {
                return None;
            }
            Key::Int(float as i64)
        }
        Value::Str(text) => match std::str::from_utf8(&text).ok().and_then(|s| s.parse::<i64>().ok()) {
            Some(int) if int.to_string().as_bytes() == text => Key::Int(int),
            _ => Key::Str(text),
        },
        Value::Array(_) | Value::Deferred(_) => return None,
    })
}

/// A cursor over the file's bytes.
struct Cursor<'a> {
    rest: &'a [u8],
    /// Whether the engine's number constants are values; a template hole takes literals only.
    constants: bool,
    /// What the program makes of a class constant, a call or an object it writes.
    rules: Option<&'a Rules>,
}

impl<'a> Cursor<'a> {
    /// Skips white space and comments. `#[` is an attribute, not a comment.
    fn skip(&mut self) -> Option<()> {
        loop {
            match self.rest {
                [b' ' | b'\t' | b'\r' | b'\n', ..] => self.rest = &self.rest[1..],
                [b'/', b'*', ..] => {
                    let end = self.rest[2..].windows(2).position(|pair| pair == b"*/")?;
                    self.rest = &self.rest[end + 4..];
                }
                [b'#', b'[', ..] => return None,
                [b'/', b'/', ..] | [b'#', ..] => {
                    while !(self.rest.is_empty() || self.rest.starts_with(b"?>")) {
                        let byte = self.rest[0];
                        self.rest = &self.rest[1..];
                        if byte == b'\n' || byte == b'\r' {
                            break;
                        }
                    }
                }
                _ => return Some(()),
            }
        }
    }

    /// Consumes `token` after trivia, if it comes next.
    fn eat(&mut self, token: &str) -> Option<bool> {
        self.skip()?;
        let found = self.rest.starts_with(token.as_bytes());
        if found {
            self.rest = &self.rest[token.len()..];
        }
        Some(found)
    }

    /// Consumes `token` or refuses the file.
    fn expect(&mut self, token: &str) -> Option<()> {
        self.eat(token)?.then_some(())
    }

    /// The identifier at the cursor, lower-cased and consumed.
    fn word(&mut self) -> Option<String> {
        Some(self.identifier()?.to_ascii_lowercase())
    }

    /// The identifier at the cursor as it is spelled, consumed; empty when there is none.
    fn identifier(&mut self) -> Option<&'a str> {
        self.skip()?;
        let length = self
            .rest
            .iter()
            .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_' || **byte >= 0x80)
            .count();
        let (word, rest) = self.rest.split_at(length);
        self.rest = rest;
        std::str::from_utf8(word).ok()
    }

    /// An operand, less any ints: `var_export()` spells the lowest int as a difference.
    fn term(&mut self, depth: usize) -> Option<Value> {
        let mut value = self.operand(depth)?;
        while self.eat("-")? {
            let (Value::Int(left), Value::Int(right)) = (value, self.operand(depth)?) else {
                return None;
            };
            value = Value::Int(left.checked_sub(right)?);
        }
        Some(value)
    }

    /// What follows a leading `\\`: an engine constant, or under `Rules` a class constant or the
    /// call of a listed function with one argument.
    fn qualified(&mut self, depth: usize) -> Option<Value> {
        let mut name = String::new();
        while let [b'\\', rest @ ..] = self.rest {
            self.rest = rest;
            if !self.rest.first().is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_' || *byte >= 0x80) {
                return None;
            }
            if !name.is_empty() {
                name.push('\\');
            }
            name.push_str(self.identifier()?);
        }
        if let Some(value) = engine_constant(&name) {
            return Some(value);
        }
        let rules = self.rules?;
        if self.eat("::")? {
            let constant = self.identifier()?;
            if constant.is_empty() || constant.eq_ignore_ascii_case("class") {
                return None;
            }
            let constant = format!("{name}::{constant}").into_bytes();
            return Some(Value::Deferred(Box::new(Deferred::Constant(constant))));
        }
        let function = rules.functions.iter().position(|known| known.eq_ignore_ascii_case(&name))?;
        self.expect("(")?;
        let argument = self.value(depth + 1)?;
        self.expect(")")?;
        Some(Value::Deferred(Box::new(Deferred::Call { function, argument })))
    }

    /// An object in the exact bytes the program writes around its value, if one starts here.
    fn object(&mut self, depth: usize) -> Option<Option<Value>> {
        let Some(rules) = self.rules else { return Some(None) };
        for (object, (head, tail)) in rules.objects.iter().enumerate() {
            if let Some(rest) = self.rest.strip_prefix(head.as_bytes()) {
                self.rest = rest;
                let body = self.value(depth + 1)?;
                self.rest = self.rest.strip_prefix(tail.as_bytes())?;
                return Some(Some(Value::Deferred(Box::new(Deferred::Object { object, body }))));
            }
        }
        Some(None)
    }

    /// One operand, then any `.` concatenation.
    fn value(&mut self, depth: usize) -> Option<Value> {
        let first = self.term(depth)?;
        if !self.eat(".")? {
            return Some(first);
        }
        let mut text = text_of(first)?;
        loop {
            text.extend(text_of(self.term(depth)?)?);
            if text.len() as u64 > crate::MAX_BYTES {
                return None;
            }
            if !self.eat(".")? {
                return Some(Value::Str(text));
            }
        }
    }

    /// A literal, a negated number or an array.
    fn operand(&mut self, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip()?;
        if let Some(object) = self.object(depth)? {
            return Some(object);
        }
        match *self.rest.first()? {
            b'\\' if self.constants => self.qualified(depth),
            b'-' => {
                self.rest = &self.rest[1..];
                match self.operand(depth + 1)? {
                    Value::Int(int) => Some(int.checked_neg().map_or(Value::Float(-(int as f64)), Value::Int)),
                    Value::Float(float) => Some(Value::Float(-float)),
                    _ => None,
                }
            }
            b'\'' => self.single_quoted(),
            b'"' => self.double_quoted(),
            b'[' => {
                self.rest = &self.rest[1..];
                self.array("]", depth)
            }
            b'0'..=b'9' => self.number(),
            b'.' if self.rest.get(1).is_some_and(u8::is_ascii_digit) => self.number(),
            _ => {
                let word = self.identifier()?;
                match word.to_ascii_lowercase().as_str() {
                    "null" => Some(Value::Null),
                    "true" => Some(Value::Bool(true)),
                    "false" => Some(Value::Bool(false)),
                    "array" => {
                        self.expect("(")?;
                        self.array(")", depth)
                    }
                    _ if self.constants => engine_constant(word),
                    _ => None,
                }
            }
        }
    }

    /// The elements of an array up to `close`.
    fn array(&mut self, close: &str, depth: usize) -> Option<Value> {
        let mut array = Array::default();
        loop {
            if self.eat(close)? {
                return Some(Value::Array(array));
            }
            let first = self.value(depth + 1)?;
            if self.eat("=>")? {
                let key = key_of(first)?;
                let value = self.value(depth + 1)?;
                array.set(key, value);
            } else {
                array.push(first)?;
            }
            if !self.eat(",")? {
                self.expect(close)?;
                return Some(Value::Array(array));
            }
        }
    }

    /// A decimal, hexadecimal, octal or binary integer, or a float.
    fn number(&mut self) -> Option<Value> {
        let mut length = 0;
        let hex = self.rest.starts_with(b"0x") || self.rest.starts_with(b"0X");
        while let Some(&byte) = self.rest.get(length) {
            let exponent_sign = !hex
                && matches!(byte, b'+' | b'-')
                && length > 0
                && matches!(self.rest[length - 1], b'e' | b'E');
            if !(byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.' && !hex || exponent_sign) {
                break;
            }
            length += 1;
        }
        let raw = std::str::from_utf8(&self.rest[..length]).ok()?;
        self.rest = &self.rest[length..];
        // `_` only separates two digits.
        let digit = |c: Option<&u8>| c.is_some_and(|c| if hex { c.is_ascii_hexdigit() } else { c.is_ascii_digit() });
        let bytes = raw.as_bytes();
        for (at, byte) in bytes.iter().enumerate() {
            if *byte == b'_' && !(at > 0 && digit(bytes.get(at - 1)) && digit(bytes.get(at + 1))) {
                return None;
            }
        }
        let text = raw.replace('_', "").to_ascii_lowercase();
        for (prefix, radix) in [("0x", 16), ("0b", 2), ("0o", 8)] {
            if let Some(digits) = text.strip_prefix(prefix) {
                return i64::from_str_radix(digits, radix).ok().map(Value::Int);
            }
        }
        if text.contains(['.', 'e']) {
            return text.parse().ok().map(Value::Float);
        }
        if text.len() > 1 && text.starts_with('0') {
            return i64::from_str_radix(&text, 8).ok().map(Value::Int);
        }
        if !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        match text.parse() {
            Ok(int) => Some(Value::Int(int)),
            Err(_) => text.parse().ok().map(Value::Float),
        }
    }

    /// The next byte of a string, consumed.
    fn byte(&mut self) -> Option<u8> {
        let (&first, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(first)
    }

    /// `'...'`, where only `\\` and `\'` are escapes.
    fn single_quoted(&mut self) -> Option<Value> {
        self.byte()?;
        let mut text = Vec::new();
        loop {
            match self.byte()? {
                b'\'' => return Some(Value::Str(text)),
                b'\\' if matches!(self.rest.first(), Some(b'\\' | b'\'')) => text.push(self.byte()?),
                byte => text.push(byte),
            }
        }
    }

    /// Up to `limit` digits of `radix` at the cursor, as their value and count.
    fn digits(&mut self, radix: u32, limit: usize) -> (u32, usize) {
        let mut value = 0u32;
        let mut count = 0;
        while count < limit {
            let Some(digit) = self.rest.first().and_then(|byte| (*byte as char).to_digit(radix)) else { break };
            value = value.saturating_mul(radix).saturating_add(digit);
            self.rest = &self.rest[1..];
            count += 1;
        }
        (value, count)
    }

    /// `"..."` with php's escapes; a string that interpolates is refused.
    fn double_quoted(&mut self) -> Option<Value> {
        self.byte()?;
        let mut text = Vec::new();
        loop {
            match self.byte()? {
                b'"' => return Some(Value::Str(text)),
                b'$' if self.rest.first().is_some_and(|next| {
                    next.is_ascii_alphabetic() || matches!(next, b'_' | b'{') || *next >= 0x80
                }) => return None,
                b'{' if self.rest.first() == Some(&b'$') => return None,
                b'\\' => match self.byte()? {
                    b'n' => text.push(b'\n'),
                    b't' => text.push(b'\t'),
                    b'r' => text.push(b'\r'),
                    b'v' => text.push(11),
                    b'e' => text.push(27),
                    b'f' => text.push(12),
                    same @ (b'\\' | b'"' | b'$') => text.push(same),
                    first @ b'0'..=b'7' => {
                        let mut value = u32::from(first - b'0');
                        let (rest, count) = self.digits(8, 2);
                        value = value * 8u32.pow(count as u32) + rest;
                        // php warns about an octal escape above one byte.
                        text.push(u8::try_from(value).ok()?);
                    }
                    letter @ (b'x' | b'X') => match self.digits(16, 2) {
                        (_, 0) => text.extend([b'\\', letter]),
                        (value, _) => text.push(value as u8),
                    },
                    b'u' if self.rest.first() == Some(&b'{') => {
                        self.byte()?;
                        let (value, count) = self.digits(16, 8);
                        if count == 0 || self.byte()? != b'}' {
                            return None;
                        }
                        let mut buffer = [0; 4];
                        text.extend_from_slice(char::from_u32(value)?.encode_utf8(&mut buffer).as_bytes());
                    }
                    other => text.extend([b'\\', other]),
                },
                byte => text.push(byte),
            }
        }
    }
}

/// The number an engine constant stands for; no program can redefine these.
fn engine_constant(name: &str) -> Option<Value> {
    Some(match name {
        "PHP_INT_MAX" => Value::Int(i64::MAX),
        "PHP_INT_MIN" => Value::Int(i64::MIN),
        "INF" => Value::Float(f64::INFINITY),
        "NAN" => Value::Float(f64::NAN),
        _ => return None,
    })
}

/// php's string form of a concatenation operand; floats and arrays are refused.
fn text_of(value: Value) -> Option<Vec<u8>> {
    match value {
        Value::Str(text) => Some(text),
        Value::Int(int) => Some(int.to_string().into_bytes()),
        Value::Null | Value::Bool(false) => Some(Vec::new()),
        Value::Bool(true) => Some(b"1".to_vec()),
        Value::Float(_) | Value::Array(_) | Value::Deferred(_) => None,
    }
}

/// The scalar literal at `offset` of `source` and the offset just past it.
pub fn scalar_at(source: &[u8], offset: usize) -> Option<(Scalar, usize)> {
    let mut cursor = Cursor { rest: source.get(offset..)?, constants: false, rules: None };
    // A leading `+` is only a number's; `-` is `Cursor::operand`'s.
    let plus = cursor.eat("+")?;
    let value = match cursor.operand(0)? {
        Value::Int(int) => Scalar::Int(int),
        Value::Float(float) => Scalar::Float(float),
        _ if plus => return None,
        Value::Null => Scalar::Null,
        Value::Bool(flag) => Scalar::Bool(flag),
        Value::Str(text) => Scalar::Str(text),
        Value::Array(_) | Value::Deferred(_) => return None,
    };
    Some((value, source.len() - cursor.rest.len()))
}

/// Appends the `serialize()` form of `value`.
pub(crate) fn write(value: &Value, out: &mut Vec<u8>) {
    match value {
        // The place of a deferred value, which the program fills.
        Value::Null | Value::Deferred(_) => out.extend_from_slice(b"N;"),
        Value::Bool(flag) => out.extend(format!("b:{};", u8::from(*flag)).bytes()),
        Value::Int(int) => out.extend(format!("i:{int};").bytes()),
        Value::Float(float) if float.is_infinite() => {
            out.extend_from_slice(if *float > 0.0 { b"d:INF;" } else { b"d:-INF;" });
        }
        Value::Float(float) if float.is_nan() => out.extend_from_slice(b"d:NAN;"),
        // `{:?}` is the shortest text that reads back to the same bits.
        Value::Float(float) => out.extend(format!("d:{float:?};").bytes()),
        Value::Str(text) => write_string(text, out),
        Value::Array(array) => {
            out.extend(format!("a:{}:{{", array.entries.len()).bytes());
            for (key, value) in &array.entries {
                match key {
                    Key::Int(int) => out.extend(format!("i:{int};").bytes()),
                    Key::Str(text) => write_string(text, out),
                }
                write(value, out);
            }
            out.push(b'}');
        }
    }
}

/// Appends one length-prefixed string.
fn write_string(text: &[u8], out: &mut Vec<u8>) {
    out.extend(format!("s:{}:\"", text.len()).bytes());
    out.extend_from_slice(text);
    out.extend_from_slice(b"\";");
}

/// Appends the `serialize()` text of `array(0 => id, 1 => array(values...))`.
pub(crate) fn write_match(id: u32, values: Vec<Scalar>, out: &mut Vec<u8>) {
    let mut list = Array::default();
    for (index, value) in values.into_iter().enumerate() {
        let value = match value {
            Scalar::Null => Value::Null,
            Scalar::Bool(flag) => Value::Bool(flag),
            Scalar::Int(int) => Value::Int(int),
            Scalar::Float(float) => Value::Float(float),
            Scalar::Str(text) => Value::Str(text),
        };
        list.set(Key::Int(index as i64), value);
    }
    let mut answer = Array::default();
    answer.set(Key::Int(0), Value::Int(id.into()));
    answer.set(Key::Int(1), Value::Array(list));
    write(&Value::Array(answer), out);
}

/// The serialized value a data file returns, or `None` when the file is anything else.
pub fn serialize_return(source: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    write(&returned(source, None)?, &mut out);
    Some(out)
}

/// The one value the file returns, read under `rules`, or `None` when the file is anything else.
pub(crate) fn returned(source: &[u8], rules: Option<&Rules>) -> Option<Value> {
    let mut cursor = Cursor { rest: source.strip_prefix(b"<?php")?, constants: true, rules };
    if !cursor.rest.first().is_some_and(u8::is_ascii_whitespace) {
        return None;
    }
    let mut word = cursor.word()?;
    if word == "declare" {
        cursor.expect("(")?;
        (cursor.word()? == "strict_types").then_some(())?;
        cursor.expect("=")?;
        cursor.expect("1")?;
        cursor.expect(")")?;
        cursor.expect(";")?;
        word = cursor.word()?;
    }
    (word == "return").then_some(())?;
    let value = cursor.value(0)?;
    cursor.expect(";")?;
    cursor.skip()?;
    // After a closing tag php prints what follows, past one newline.
    if !matches!(cursor.rest, b"" | b"?>" | b"?>\n" | b"?>\r\n") {
        return None;
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    //! Unit tests of the grammar and of the serialized form.

    use super::*;

    /// The serialized answer for `return <literal>;`.
    fn answer(literal: &str) -> Option<Vec<u8>> {
        serialize_return(format!("<?php // c\n\nreturn {literal};\n").as_bytes())
    }

    /// Walks one serialized value, refusing every tag but `N b i d s a`.
    fn check_tags(mut text: &[u8]) -> &[u8] {
        let tag = text[0];
        assert!(b"Nbidsa".contains(&tag), "forbidden tag {}", tag as char);
        match tag {
            b'N' => &text[2..],
            b'b' | b'i' | b'd' => &text[text.iter().position(|b| *b == b';').unwrap() + 1..],
            _ => {
                let colon = 2 + text[2..].iter().position(|b| *b == b':').unwrap();
                let count: usize = std::str::from_utf8(&text[2..colon]).unwrap().parse().unwrap();
                if tag == b's' {
                    return &text[colon + 2 + count + 2..];
                }
                text = &text[colon + 2..];
                for _ in 0..count * 2 {
                    text = check_tags(text);
                }
                &text[1..]
            }
        }
    }

    /// Only data tags are ever written, whatever the strings contain.
    #[test]
    fn only_data_tags_are_emitted() {
        let text = answer(r#"['O:8:"stdClass":0:{}' => [null, true, -1, 1.5, "a\0?>C:1"], 'r' => array()]"#).unwrap();
        assert_eq!(check_tags(&text), b"");
    }

    /// Strings are bytes and keys follow php.
    #[test]
    fn bytes_and_keys() {
        assert_eq!(answer(r#""\x00\xff\0""#).unwrap(), b"s:3:\"\x00\xff\x00\";");
        assert_eq!(
            answer("['5' => 1, true => 2, '05' => 3, -7 => 4, 5, 5 => 6]").unwrap(),
            b"a:5:{i:5;i:6;i:1;i:2;s:2:\"05\";i:3;i:-7;i:4;i:6;i:5;}"
        );
    }

    /// The value and end offset of the scalar at the start of `text`.
    fn scalar(text: &[u8]) -> Option<(Scalar, usize)> {
        scalar_at(text, 0)
    }

    /// Both quote styles resolve their own escapes, and the end offset is just past the quote.
    #[test]
    fn scalar_strings_and_escapes() {
        assert_eq!(scalar(br#"'a\'b\\c\n';"#), Some((Scalar::Str(b"a'b\\c\\n".to_vec()), 11)));
        assert_eq!(scalar(br#""a\nb\x41\101\u{e9}\$\q","#), Some((Scalar::Str(b"a\nbAA\xc3\xa9$\\q".to_vec()), 24)));
        assert_eq!(scalar_at(b"x = 'y' rest", 3), Some((Scalar::Str(b"y".to_vec()), 7)));
        assert_eq!(scalar(b"/* c */ null)"), Some((Scalar::Null, 12)));
        assert_eq!(scalar(b"TRUE,"), Some((Scalar::Bool(true), 4)));
        assert_eq!(scalar(b"false"), Some((Scalar::Bool(false), 5)));
    }

    /// Signed numbers, and an int past the range is the float php makes of it.
    #[test]
    fn scalar_numbers_overflow_to_float() {
        assert_eq!(scalar(b"-42;"), Some((Scalar::Int(-42), 3)));
        assert_eq!(scalar(b"+7"), Some((Scalar::Int(7), 2)));
        assert_eq!(scalar(b"- 1.5e2]"), Some((Scalar::Float(-150.0), 7)));
        assert_eq!(scalar(b"9223372036854775807"), Some((Scalar::Int(i64::MAX), 19)));
        assert_eq!(scalar(b"9223372036854775808"), Some((Scalar::Float(9223372036854775808.0), 19)));
        assert_eq!(scalar(b"-9223372036854775808"), Some((Scalar::Float(-9223372036854775808.0), 20)));
    }

    /// Unterminated, interpolating, non-scalar and malformed input is refused.
    #[test]
    fn scalar_refuses_malformed_input() {
        for text in [
            "", "  ", "'open", "\"open", "\"a$b\"", "\"\\u{110000}\"", "[1]", "array()", "FOO", "nullx",
            "$x", "-'1'", "+'1'", "+true", "-null", "1abc", "08", "1__0", "0x", "1e", "/* open", "#[A] 1",
        ] {
            assert_eq!(scalar(text.as_bytes()), None, "{text}");
        }
        assert_eq!(scalar_at(b"1", 2), None);
    }

    /// The engine's number constants and the difference `var_export()` spells the lowest int as.
    #[test]
    fn engine_constants_and_differences() {
        assert_eq!(answer("[PHP_INT_MAX, \\PHP_INT_MIN]").unwrap(), format!("a:2:{{i:0;i:{};i:1;i:{};}}", i64::MAX, i64::MIN).into_bytes());
        assert_eq!(answer("-9223372036854775807-1").unwrap(), b"i:-9223372036854775808;");
        assert_eq!(answer("[INF, -INF, NAN]").unwrap(), b"a:3:{i:0;d:INF;i:1;d:-INF;i:2;d:NAN;}");
        for literal in ["php_int_max", "\\FOO", "\\A::B", "\\f([])", "1.5-1", "'a'-1", "-9223372036854775807-2"] {
            assert_eq!(answer(literal), None, "{literal}");
        }
    }

    /// Everything outside the grammar is refused.
    #[test]
    fn refuses_code() {
        for literal in [
            "FOO", "$x", "f()", "new C", "C::class", "\"a$b\"", "\"{$b}\"", "<<<X\nX\n", "1 + 1",
            "[1.5 => 1]", "[null => 1]", "[...[1]]", "1; echo 2", "__DIR__ . 'x'", "[1,,2]", "08",
        ] {
            assert_eq!(answer(literal), None, "{literal}");
        }
        assert_eq!(serialize_return(b"<?php return 1; ?>\nhtml"), None);
        assert_eq!(serialize_return(b"<?php return [1"), None);
    }
}
