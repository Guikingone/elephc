//! Purpose:
//! Matches a file written after the build against the sources the build compiled with "holes": the
//! file is accepted when every byte outside the holes is the compiled one and each hole holds one
//! scalar literal, whose value the compiled unit then receives.
//!
//! Called from:
//! - The compiler, which builds the templates and encodes their table into the binary.
//! - `elephc_datafile_match()`, on the runtime include of a path the build never saw.
//!
//! Key details:
//! - The match and the values come from the one buffer the caller read.
//! - A hole starts exactly at its literal: no white space, comment or sign may be added there.
//! - The table is little-endian: the template count, then per template its identifier, its chunk
//!   count and each chunk as length and bytes. A template of `n` chunks has `n - 1` holes.
//!   The rules of `crate::deferred` follow.

use crate::parse::{scalar_at, write_match, Scalar};
use std::cell::RefCell;

thread_local! { static MATCH: RefCell<Vec<u8>> = RefCell::new(Vec::new()); }

/// The serialized `array(0 => id, 1 => values)` for the file at `path` under `root`, or `None`
/// when it is unreadable or matches no template of `table`. A file the program writes with its
/// own calls and objects answers under `crate::deferred::DEFERRED_ID` instead.
pub fn read_match(path: &[u8], root: &[u8], table: &[u8]) -> Option<Vec<u8>> {
    let source = crate::source(path, root)?;
    let Some((id, values)) = match_table(table, &source) else {
        return crate::deferred::read(after_templates(table)?, &source);
    };
    let mut out = Vec::new();
    write_match(id, values, &mut out);
    Some(out)
}

/// C entry of [`read_match`]: a borrowed pointer to the answer with its length in `out_len`, or
/// null. The buffer lives until the thread's next call.
///
/// # Safety
/// Each pointer must be readable for its length, and `out_len` writable.
#[no_mangle]
pub unsafe extern "C" fn elephc_datafile_match(
    path: *const u8,
    path_len: usize,
    root: *const u8,
    root_len: usize,
    table: *const u8,
    table_len: usize,
    out_len: *mut usize,
) -> *const u8 {
    let answer = std::panic::catch_unwind(|| {
        read_match(
            std::slice::from_raw_parts(path, path_len),
            std::slice::from_raw_parts(root, root_len),
            std::slice::from_raw_parts(table, table_len),
        )
    });
    let Ok(Some(text)) = answer else { return std::ptr::null() };
    MATCH.with(|slot| {
        *slot.borrow_mut() = text;
        let slot = slot.borrow();
        *out_len = slot.len();
        slot.as_ptr()
    })
}

/// A compiled source cut at its holes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    /// The number the caller knows the compiled unit by.
    pub id: u32,
    /// The fixed bytes before the first hole, between two holes and after the last one.
    pub chunks: Vec<Vec<u8>>,
}

impl Template {
    /// Cuts `source` at the holes `(start, end)`, which are ordered and do not overlap.
    pub fn cut(id: u32, source: &[u8], holes: &[(usize, usize)]) -> Self {
        let mut chunks = Vec::with_capacity(holes.len() + 1);
        let mut at = 0;
        for &(start, end) in holes {
            chunks.push(source[at..start].to_vec());
            at = end;
        }
        chunks.push(source[at..].to_vec());
        Self { id, chunks }
    }

    /// The number of fixed bytes.
    fn fixed_length(&self) -> usize {
        self.chunks.iter().map(Vec::len).sum()
    }

    /// The values the holes of `source` hold, or `None` when `source` is not this template.
    pub fn values(&self, source: &[u8]) -> Option<Vec<Scalar>> {
        let (first, rest) = self.chunks.split_first()?;
        let mut remaining = source.strip_prefix(first.as_slice())?;
        let mut values = Vec::with_capacity(rest.len());
        for chunk in rest {
            // `scalar_at` skips trivia and a leading `+`: a hole admits neither.
            if !starts_a_literal(remaining) {
                return None;
            }
            let (value, end) = scalar_at(remaining, 0)?;
            values.push(value);
            remaining = remaining[end..].strip_prefix(chunk.as_slice())?;
        }
        remaining.is_empty().then_some(values)
    }
}

/// Whether `source` begins with the first byte of a literal rather than trivia or a sign.
fn starts_a_literal(source: &[u8]) -> bool {
    source
        .first()
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'\'' | b'"' | b'.'))
}

/// The bytes of the table holding `templates`, the one with the most fixed bytes first so that a
/// file matching several is answered by the most specific.
pub fn encode_table(templates: &[Template]) -> Vec<u8> {
    let mut ordered: Vec<&Template> = templates.iter().collect();
    ordered.sort_by(|left, right| {
        right.fixed_length().cmp(&left.fixed_length()).then(left.id.cmp(&right.id))
    });
    let mut out = (ordered.len() as u32).to_le_bytes().to_vec();
    for template in ordered {
        out.extend(template.id.to_le_bytes());
        out.extend((template.chunks.len() as u32).to_le_bytes());
        for chunk in &template.chunks {
            out.extend((chunk.len() as u32).to_le_bytes());
            out.extend_from_slice(chunk);
        }
    }
    out
}

/// Reads the next `length` bytes of the table.
pub(crate) fn take<'a>(table: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
    if length > table.len() {
        return None;
    }
    let (head, tail) = table.split_at(length);
    *table = tail;
    Some(head)
}

/// Reads the next number of the table.
pub(crate) fn number(table: &mut &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(take(table, 4)?.try_into().ok()?))
}

/// What follows the templates of `table`.
fn after_templates(mut table: &[u8]) -> Option<&[u8]> {
    for _ in 0..number(&mut table)? {
        number(&mut table)?;
        for _ in 0..number(&mut table)? {
            let length = number(&mut table)? as usize;
            take(&mut table, length)?;
        }
    }
    Some(table)
}

/// The first template of the encoded `table` that `source` matches, with its hole values.
pub fn match_table(mut table: &[u8], source: &[u8]) -> Option<(u32, Vec<Scalar>)> {
    for _ in 0..number(&mut table)? {
        let id = number(&mut table)?;
        let count = number(&mut table)?;
        let mut chunks = Vec::new();
        for _ in 0..count {
            let length = number(&mut table)? as usize;
            chunks.push(take(&mut table, length)?.to_vec());
        }
        if let Some(values) = (Template { id, chunks }).values(source) {
            return Some((id, values));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    //! Unit tests of the hole matching and of the encoded table.

    use super::*;

    /// The template of `source` with one hole around each of `literals`, found in order.
    fn template(source: &str, literals: &[&str]) -> Template {
        let mut at = 0;
        let holes: Vec<(usize, usize)> = literals
            .iter()
            .map(|literal| {
                let start = at + source[at..].find(literal).expect("literal in source");
                at = start + literal.len();
                (start, at)
            })
            .collect();
        Template::cut(7, source.as_bytes(), &holes)
    }

    const ENTRY: &str = "<?php\n$a = ['id' => 'x1', 'time' => 17];\nreturn $a;\n";

    /// The exact source and every new literal in the holes match, with the values of the file.
    #[test]
    fn holes_take_the_values_of_the_file() {
        let template = template(ENTRY, &["'x1'", "17"]);
        assert_eq!(
            template.values(ENTRY.as_bytes()),
            Some(vec![Scalar::Str(b"x1".to_vec()), Scalar::Int(17)])
        );
        let changed = "<?php\n$a = ['id' => \"a\\n\\0\", 'time' => 1.5];\nreturn $a;\n";
        assert_eq!(
            template.values(changed.as_bytes()),
            Some(vec![Scalar::Str(b"a\n\0".to_vec()), Scalar::Float(1.5)])
        );
        for other in ["true", "false", "null", "'it\\'s'"] {
            assert!(template.values(ENTRY.replace("17", other).as_bytes()).is_some(), "{other}");
        }
    }

    /// Any other change is refused: fixed bytes, trivia or a sign in a hole, two operands,
    /// interpolation, a heredoc, a truncated file and code after the end.
    #[test]
    fn any_other_change_is_refused() {
        let template = template(ENTRY, &["'x1'", "17"]);
        for changed in [
            ENTRY.replace("'id'", "'jd'"),
            ENTRY.replace("$a = ", "$b = "),
            ENTRY.replace("17", " 17"),
            ENTRY.replace("17", "-17"),
            ENTRY.replace("17", "+17"),
            ENTRY.replace("17", "/* c */ 17"),
            ENTRY.replace("17", "1 + 1"),
            ENTRY.replace("17", "PHP_INT_MAX"),
            ENTRY.replace("17", "trueX"),
            ENTRY.replace("17", "[17]"),
            ENTRY.replace("'x1'", "\"x$y\""),
            ENTRY.replace("'x1'", "<<<A\nx1\nA\n"),
            ENTRY.replace("'x1'", "'x1' . 'y'"),
            ENTRY[..ENTRY.len() - 4].to_string(),
            format!("{ENTRY}system('id');\n"),
        ] {
            assert_eq!(template.values(changed.as_bytes()), None, "{changed}");
        }
    }

    /// A file is answered by the template with the most fixed bytes among those it matches.
    #[test]
    fn the_table_prefers_the_most_specific_template() {
        let mut wide = template(ENTRY, &["'x1'", "17"]);
        wide.id = 1;
        let mut narrow = template(ENTRY, &["17"]);
        narrow.id = 2;
        let table = encode_table(&[wide, narrow]);
        assert_eq!(match_table(&table, ENTRY.as_bytes()), Some((2, vec![Scalar::Int(17)])));
        let other = ENTRY.replace("x1", "y2");
        assert_eq!(match_table(&table, other.as_bytes()).map(|(id, _)| id), Some(1));
        assert_eq!(match_table(&table, b"<?php\n"), None);
        let mut serialized = Vec::new();
        write_match(2, vec![Scalar::Int(17)], &mut serialized);
        assert_eq!(serialized, b"a:2:{i:0;i:2;i:1;a:1:{i:0;i:17;}}".to_vec());
        assert_eq!(match_table(&table[..table.len() - 1], other.as_bytes()).map(|(id, _)| id), None);
    }
}
