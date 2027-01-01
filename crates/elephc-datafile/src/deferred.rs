//! Purpose:
//! Reads a data file the program wrote with its own calls, objects and class constants (a cache
//! entry holding an object), as a description compiled code turns into the value.
//!
//! Called from:
//! - `crate::template::read_match()`, for a file no template matches.
//!
//! Key details:
//! - The program's own text gives the rules: the exact bytes it writes around an object's value
//!   and the functions it writes calls of. Anything else is refused as in a plain data file.
//! - An expression is `array(0 => value, 1 => places)`: the value holds null where a place
//!   `array(path, kind, which, expression)` puts a class constant (kind 0, `which` its name), the
//!   result of function number `which` (1) or an object of class number `which` (2).

use crate::parse::{returned, write, Array, Key, Value};
use crate::template::{number, take};

/// What the answer holds in place of a template's identifier.
pub const DEFERRED_ID: i64 = -1;

/// What a program writes into its files besides literals.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Rules {
    /// The bytes before and after the value of each object.
    pub objects: Vec<(String, String)>,
    /// The functions called with one argument, without their leading `\`.
    pub functions: Vec<String>,
}

/// A value only the program can make.
pub(crate) enum Deferred {
    /// `\A\B::C`: a class constant or an enum case.
    Constant(Vec<u8>),
    Call { function: usize, argument: Value },
    Object { object: usize, body: Value },
}

impl Rules {
    /// Whether the program writes neither an object nor a call.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty() && self.functions.is_empty()
    }

    /// Appends the rules to the table of templates: each list as its count and its texts.
    pub fn encode(&self, out: &mut Vec<u8>) {
        let mut text = |text: &str| {
            out.extend((text.len() as u32).to_le_bytes());
            out.extend_from_slice(text.as_bytes());
        };
        // A count is written as the decimal text of its own entry, so one shape serves the table.
        text(&self.objects.len().to_string());
        for (head, tail) in &self.objects {
            text(head);
            text(tail);
        }
        text(&self.functions.len().to_string());
        self.functions.iter().for_each(|function| text(function));
    }

    /// Reads back what `encode()` wrote; `None` for an absent or truncated section.
    fn decode(mut table: &[u8]) -> Option<Self> {
        let mut text = || {
            let length = number(&mut table)? as usize;
            Some(std::str::from_utf8(take(&mut table, length)?).ok()?.to_string())
        };
        let mut rules = Self::default();
        for _ in 0..text()?.parse::<usize>().ok()? {
            rules.objects.push((text()?, text()?));
        }
        for _ in 0..text()?.parse::<usize>().ok()? {
            rules.functions.push(text()?);
        }
        Some(rules)
    }
}

/// The serialized `array(0 => DEFERRED_ID, 1 => expression)` of `source` under the encoded
/// `rules`, or `None` when it is refused or defers nothing: the plain reader answers it then.
pub(crate) fn read(rules: &[u8], source: &[u8]) -> Option<Vec<u8>> {
    let value = returned(source, Some(&Rules::decode(rules)?))?;
    if !defers(&value) {
        return None;
    }
    let mut out = Vec::new();
    write(&list(vec![Value::Int(DEFERRED_ID), expression(value)]), &mut out);
    Some(out)
}

/// Whether `value` holds a deferred value.
fn defers(value: &Value) -> bool {
    match value {
        Value::Deferred(_) => true,
        Value::Array(array) => array.entries.iter().any(|(_, value)| defers(value)),
        _ => false,
    }
}

/// A list of `values`.
fn list(values: Vec<Value>) -> Value {
    let mut array = Array::default();
    for (index, value) in values.into_iter().enumerate() {
        array.set(Key::Int(index as i64), value);
    }
    Value::Array(array)
}

/// The description of `value` and of everything deferred in it.
fn expression(mut value: Value) -> Value {
    let mut places = Vec::new();
    collect(&mut value, &mut Vec::new(), &mut places);
    list(vec![value, list(places)])
}

/// Moves each deferred value under `value` to `places` with its path, leaving null.
fn collect(value: &mut Value, path: &mut Vec<Key>, places: &mut Vec<Value>) {
    match value {
        Value::Array(array) => {
            for (key, value) in &mut array.entries {
                path.push(key.clone());
                collect(value, path, places);
                path.pop();
            }
        }
        Value::Deferred(_) => {
            let Value::Deferred(deferred) = std::mem::replace(value, Value::Null) else { return };
            let (kind, which, body) = match *deferred {
                Deferred::Constant(name) => (0, Value::Str(name), Value::Null),
                Deferred::Call { function, argument } => {
                    (1, Value::Int(function as i64), expression(argument))
                }
                Deferred::Object { object, body } => {
                    (2, Value::Int(object as i64), expression(body))
                }
            };
            let path = path
                .iter()
                .map(|key| match key {
                    Key::Int(int) => Value::Int(*int),
                    Key::Str(text) => Value::Str(text.clone()),
                })
                .collect();
            places.push(list(vec![list(path), Value::Int(kind), which, body]));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests of the rules and of the description.

    use super::*;

    /// The rules of a program writing one object shape and one call.
    fn rules() -> Vec<u8> {
        let rules = Rules {
            objects: vec![("new class() implements \\I { public function v(): mixed { return ".into(), "; } }".into())],
            functions: vec!["make".into()],
        };
        let mut out = Vec::new();
        rules.encode(&mut out);
        assert_eq!(Rules::decode(&out), Some(rules));
        assert_eq!(Rules::decode(&out[..out.len() - 1]), None);
        out
    }

    /// The description of `return <value>;`.
    fn answer(value: &str) -> Option<String> {
        let source = format!("<?php //k\n\nreturn {value};\n");
        read(&rules(), source.as_bytes()).map(|text| String::from_utf8(text).unwrap())
    }

    /// An object, the call in it and a class constant are described with the place of each.
    #[test]
    fn deferred_values_are_described_by_place() {
        assert_eq!(
            answer("[PHP_INT_MAX, 'k' => \\A\\E::X]").unwrap(),
            format!("a:2:{{i:0;i:-1;i:1;a:2:{{i:0;a:2:{{i:0;i:{};s:1:\"k\";N;}}i:1;a:1:{{i:0;a:4:{{i:0;a:1:{{i:0;s:1:\"k\";}}i:1;i:0;i:2;s:6:\"A\\E::X\";i:3;N;}}}}}}}}", i64::MAX)
        );
        let object = answer("[1, new class() implements \\I { public function v(): mixed { return \\make(['a' => 1]); } }]").unwrap();
        assert!(object.contains("i:1;i:2;i:2;i:0;i:3;a:2:{i:0;N;i:1;a:1:{i:0;a:4:{i:0;a:0:{}i:1;i:1;i:2;i:0;i:3;a:2:{i:0;a:1:{s:1:\"a\";i:1;}"), "{object}");
    }

    /// Another class body, another function, code in the value, and a file deferring nothing.
    #[test]
    fn other_code_is_refused() {
        for value in [
            "[1, 2]",
            "\\system('id')",
            "make([1])",
            "\\make()",
            "\\make(1, 2)",
            "\\make($x)",
            "\\A::class",
            "\\A::X()",
            "\\A::$x",
            "new \\A",
            "new class() implements \\I { public function v(): mixed { return 1; } function w() {} }",
            "new class() implements \\J { public function v(): mixed { return 1; } }",
            "['a' . \\A::X]",
            "[\\A::X => 1]",
        ] {
            assert_eq!(answer(value), None, "{value}");
        }
    }
}
