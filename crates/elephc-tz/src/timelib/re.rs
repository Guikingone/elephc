//! Purpose:
//! A tiny longest-match regular-expression engine used to port timelib's re2c scanner
//! (`parse_date.re`). Patterns are built from combinators and evaluated as end-position sets,
//! which reproduces re2c's "longest match, earliest rule wins" semantics exactly.
//!
//! Called from:
//! - `super::rules` builds every named pattern and rule with these combinators.
//! - `super::scan` asks each rule for its longest match at the scanner cursor.
//!
//! Key details:
//! - Single-quoted re2c literals are case-insensitive (`ilit`); double-quoted ones are not (`lit`).
//! - The input is virtually padded with NUL bytes (re2c's `YYMAXFILL` padding): `at()` yields `0`
//!   past the end, and no match may extend more than `PAD` bytes beyond the real input.

/// How far past the real input a match may reach into the virtual NUL padding.
pub(super) const PAD: usize = 32;

/// One regular-expression node.
#[derive(Clone)]
pub(super) enum Re {
    /// Case-sensitive byte string.
    Lit(Vec<u8>),
    /// Case-insensitive (ASCII) byte string.
    ILit(Vec<u8>),
    /// One byte out of a 256-entry membership table.
    Set(Box<[bool; 256]>),
    /// Concatenation.
    Seq(Vec<Re>),
    /// Alternation.
    Alt(Vec<Re>),
    /// Zero or one.
    Opt(Box<Re>),
    /// Zero or more.
    Star(Box<Re>),
    /// One or more.
    Plus(Box<Re>),
    /// Bounded repetition `{min,max}`.
    Rep(Box<Re>, usize, usize),
}

/// Case-sensitive literal (`"text"` in re2c).
pub(super) fn lit(s: &str) -> Re {
    Re::Lit(s.as_bytes().to_vec())
}

/// Case-insensitive literal (`'text'` in re2c).
pub(super) fn ilit(s: &str) -> Re {
    Re::ILit(s.as_bytes().to_vec())
}

/// Character class from a spec such as `"0-9a-f_"`: `a-b` is a range, a trailing or leading `-`
/// is a literal dash.
pub(super) fn cls(spec: &str) -> Re {
    let b = spec.as_bytes();
    let mut set = Box::new([false; 256]);
    let mut i = 0;
    while i < b.len() {
        if i + 2 < b.len() && b[i + 1] == b'-' {
            for c in b[i]..=b[i + 2] {
                set[c as usize] = true;
            }
            i += 3;
        } else {
            set[b[i] as usize] = true;
            i += 1;
        }
    }
    Re::Set(set)
}

/// Sequence builder.
pub(super) fn seq(v: Vec<Re>) -> Re {
    Re::Seq(v)
}

/// Alternation builder.
pub(super) fn alt(v: Vec<Re>) -> Re {
    Re::Alt(v)
}

/// `r?`.
pub(super) fn opt(r: Re) -> Re {
    Re::Opt(Box::new(r))
}

/// `r*`.
pub(super) fn star(r: Re) -> Re {
    Re::Star(Box::new(r))
}

/// `r+`.
pub(super) fn plus(r: Re) -> Re {
    Re::Plus(Box::new(r))
}

/// `r{min,max}`.
pub(super) fn rep(r: Re, min: usize, max: usize) -> Re {
    Re::Rep(Box::new(r), min, max)
}

/// Sequence macro: `seq![a, b, c]`.
macro_rules! seq {
    ($($e:expr),+ $(,)?) => { $crate::timelib::re::seq(vec![$($e),+]) };
}
/// Alternation macro: `alt![a, b, c]`.
macro_rules! alt {
    ($($e:expr),+ $(,)?) => { $crate::timelib::re::alt(vec![$($e),+]) };
}

/// Sorted, de-duplicated set of end offsets.
type Ends = Vec<usize>;

/// Normalizes an end set (sort + dedup).
fn norm(mut v: Ends) -> Ends {
    v.sort_unstable();
    v.dedup();
    v
}

/// Reads the byte at `p`, treating everything past the input as NUL padding.
#[inline]
fn at(inp: &[u8], p: usize) -> u8 {
    if p < inp.len() {
        inp[p]
    } else {
        0
    }
}

/// Advances every start position through `re`, returning the set of reachable end positions.
fn step(re: &Re, inp: &[u8], starts: &[usize]) -> Ends {
    let limit = inp.len() + PAD;
    match re {
        Re::Lit(l) => starts
            .iter()
            .filter(|&&p| (0..l.len()).all(|k| at(inp, p + k) == l[k]) && p + l.len() <= limit)
            .map(|&p| p + l.len())
            .collect(),
        Re::ILit(l) => starts
            .iter()
            .filter(|&&p| {
                (0..l.len()).all(|k| at(inp, p + k).eq_ignore_ascii_case(&l[k]))
                    && p + l.len() <= limit
            })
            .map(|&p| p + l.len())
            .collect(),
        Re::Set(set) => starts
            .iter()
            .filter(|&&p| p < limit && set[at(inp, p) as usize])
            .map(|&p| p + 1)
            .collect(),
        Re::Seq(v) => {
            let mut cur: Ends = starts.to_vec();
            for r in v {
                if cur.is_empty() {
                    break;
                }
                cur = step(r, inp, &cur);
            }
            cur
        }
        Re::Alt(v) => {
            let mut out = Vec::new();
            for r in v {
                out.extend(step(r, inp, starts));
            }
            norm(out)
        }
        Re::Opt(r) => {
            let mut out = starts.to_vec();
            out.extend(step(r, inp, starts));
            norm(out)
        }
        Re::Star(r) => {
            let mut all: Ends = norm(starts.to_vec());
            let mut frontier = all.clone();
            while !frontier.is_empty() {
                let next = step(r, inp, &frontier);
                let fresh: Ends = norm(next)
                    .into_iter()
                    .filter(|p| all.binary_search(p).is_err())
                    .collect();
                if fresh.is_empty() {
                    break;
                }
                all.extend(fresh.iter().copied());
                all = norm(all);
                frontier = fresh;
            }
            all
        }
        Re::Plus(r) => {
            let first = step(r, inp, starts);
            step(&Re::Star(r.clone()), inp, &first)
        }
        Re::Rep(r, min, max) => {
            let mut cur: Ends = norm(starts.to_vec());
            for _ in 0..*min {
                cur = norm(step(r, inp, &cur));
                if cur.is_empty() {
                    return cur;
                }
            }
            let mut all = cur.clone();
            for _ in *min..*max {
                cur = norm(step(r, inp, &cur));
                if cur.is_empty() {
                    break;
                }
                all.extend(cur.iter().copied());
            }
            norm(all)
        }
    }
}

/// Longest match of `re` starting at `pos`, as an end offset (`None` when it does not match).
pub(super) fn longest(re: &Re, inp: &[u8], pos: usize) -> Option<usize> {
    step(re, inp, &[pos]).last().copied()
}

/// Computes which first bytes could begin a non-empty match of `re` (a conservative superset).
pub(super) fn first_bytes(re: &Re, out: &mut [bool; 256]) -> bool {
    // Returns true when `re` can match the empty string.
    match re {
        Re::Lit(l) => {
            if let Some(&c) = l.first() {
                out[c as usize] = true;
                false
            } else {
                true
            }
        }
        Re::ILit(l) => {
            if let Some(&c) = l.first() {
                out[c.to_ascii_lowercase() as usize] = true;
                out[c.to_ascii_uppercase() as usize] = true;
                false
            } else {
                true
            }
        }
        Re::Set(s) => {
            for (i, &b) in s.iter().enumerate() {
                if b {
                    out[i] = true;
                }
            }
            false
        }
        Re::Seq(v) => {
            for r in v {
                if !first_bytes(r, out) {
                    return false;
                }
            }
            true
        }
        Re::Alt(v) => {
            let mut e = false;
            for r in v {
                e |= first_bytes(r, out);
            }
            e
        }
        Re::Opt(r) | Re::Star(r) => {
            first_bytes(r, out);
            true
        }
        Re::Plus(r) => first_bytes(r, out),
        Re::Rep(r, min, _) => {
            let e = first_bytes(r, out);
            e || *min == 0
        }
    }
}
