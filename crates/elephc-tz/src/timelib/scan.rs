//! Purpose:
//! The tokenizer/actions half of the timelib port: walks the rule table at the cursor, picks the
//! longest (earliest on ties) match and runs the corresponding `parse_date.re` action, filling a
//! `Time` and collecting timelib's errors and warnings.
//!
//! Called from:
//! - `super::parse` (the public entry of the module).
//!
//! Key details:
//! - Actions re-scan the matched text with timelib's own pointer helpers (`get_nr`, `get_month`,
//!   `lookup_relunit`...), ported verbatim, instead of using capture groups.
//! - The matched text is a C string: a NUL (the `meridian` rule consumes one) ends it.
//! - Arithmetic that depends on untrusted digits is wrapping, never panicking.

use super::calc::{daynr_from_weeknr, valid_date, valid_time};
use super::model::*;
use super::dfa::longest_rule;
use super::rules::{rules, Rule};
use super::zone;

/// Cursor over one matched token, with C-string semantics (a NUL ends the text).
pub(super) struct Ptr {
    b: Vec<u8>,
    pub(super) p: usize,
}

impl Ptr {
    /// A cursor at the start of `text`.
    pub(super) fn new(text: &[u8]) -> Ptr {
        Ptr { b: text.to_vec(), p: 0 }
    }

    /// Current byte, `0` at the end or at an embedded NUL.
    pub(super) fn ch(&self) -> u8 {
        self.at(0)
    }

    /// Byte `k` positions ahead, `0` past the end or at/after a NUL.
    fn at(&self, k: usize) -> u8 {
        for j in 0..=k {
            match self.b.get(self.p + j) {
                Some(&c) if c != 0 => {}
                _ => return 0,
            }
        }
        self.b[self.p + k]
    }

    /// Advances one byte.
    pub(super) fn inc(&mut self) {
        self.p += 1;
    }

    /// True when the text at the cursor starts with `s` ignoring ASCII case.
    fn starts_ci(&self, s: &str) -> bool {
        s.bytes().enumerate().all(|(k, c)| self.at(k).eq_ignore_ascii_case(&c))
    }
}

/// `strtoll(digits)` with saturation, as `ERANGE` clamps.
fn strtoll(digits: &[u8], neg: bool) -> (i64, bool) {
    let mut v: i128 = 0;
    let mut overflow = false;
    for &c in digits {
        v = v * 10 + (c - b'0') as i128;
        if v > i64::MAX as i128 + 1 {
            overflow = true;
            v = i64::MAX as i128 + 1;
        }
    }
    let v = if neg { -v } else { v };
    if v > i64::MAX as i128 {
        (i64::MAX, true)
    } else if v < i64::MIN as i128 {
        (i64::MIN, true)
    } else {
        (v as i64, overflow)
    }
}

/// `strtol(begin, NULL, 10)` on a digit run (stops at the first non-digit).
fn strtol_digits(b: &[u8]) -> i64 {
    let n = b.iter().take_while(|c| c.is_ascii_digit()).count();
    strtoll(&b[..n], false).0
}

/// Relative unit categories of `timelib_relunit_lookup`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Unit {
    Micro,
    Second,
    Minute,
    Hour,
    Day,
    Month,
    Year,
    Weekday,
    Special,
}

/// `timelib_relunit_lookup`: name → (unit, multiplier).
fn relunit_table(word: &[u8]) -> Option<(Unit, i64)> {
    let w = word.to_ascii_lowercase();
    let w = w.as_slice();
    let micro = "\u{b5}".as_bytes();
    let r = match w {
        b"ms" | b"msec" | b"msecs" | b"millisecond" | b"milliseconds" => (Unit::Micro, 1000),
        b"usec" | b"usecs" | b"microsecond" | b"microseconds" => (Unit::Micro, 1),
        b"sec" | b"secs" | b"second" | b"seconds" => (Unit::Second, 1),
        b"min" | b"mins" | b"minute" | b"minutes" => (Unit::Minute, 1),
        b"hour" | b"hours" => (Unit::Hour, 1),
        b"day" | b"days" => (Unit::Day, 1),
        b"week" | b"weeks" => (Unit::Day, 7),
        b"fortnight" | b"fortnights" | b"forthnight" | b"forthnights" => (Unit::Day, 14),
        b"month" | b"months" => (Unit::Month, 1),
        b"year" | b"years" => (Unit::Year, 1),
        b"mondays" | b"monday" | b"mon" => (Unit::Weekday, 1),
        b"tuesdays" | b"tuesday" | b"tue" => (Unit::Weekday, 2),
        b"wednesdays" | b"wednesday" | b"wed" => (Unit::Weekday, 3),
        b"thursdays" | b"thursday" | b"thu" => (Unit::Weekday, 4),
        b"fridays" | b"friday" | b"fri" => (Unit::Weekday, 5),
        b"saturdays" | b"saturday" | b"sat" => (Unit::Weekday, 6),
        b"sundays" | b"sunday" | b"sun" => (Unit::Weekday, 0),
        b"weekday" | b"weekdays" => (Unit::Special, SPECIAL_WEEKDAY as i64),
        _ => {
            // The µ-prefixed spellings: µs, µsec, µsecs.
            if w.starts_with(micro) {
                match &w[micro.len()..] {
                    b"s" | b"sec" | b"secs" => return Some((Unit::Micro, 1)),
                    _ => return None,
                }
            }
            return None;
        }
    };
    Some(r)
}

/// `timelib_reltext_lookup`: word → (value, behavior); `None` when unknown.
fn reltext_table(word: &[u8]) -> Option<(i64, i64)> {
    let w = word.to_ascii_lowercase();
    Some(match w.as_slice() {
        b"first" | b"next" => (1, 0),
        b"second" => (2, 0),
        b"third" => (3, 0),
        b"fourth" => (4, 0),
        b"fifth" => (5, 0),
        b"sixth" => (6, 0),
        b"seventh" => (7, 0),
        b"eight" | b"eighth" => (8, 0),
        b"ninth" => (9, 0),
        b"tenth" => (10, 0),
        b"eleventh" => (11, 0),
        b"twelfth" => (12, 0),
        b"last" | b"previous" => (-1, 0),
        b"this" => (0, 1),
        _ => return None,
    })
}

/// `timelib_month_lookup`: word → month number (0 when unknown).
fn month_table(word: &[u8]) -> i64 {
    let w = word.to_ascii_lowercase();
    match w.as_slice() {
        b"jan" | b"january" | b"i" => 1,
        b"feb" | b"february" | b"ii" => 2,
        b"mar" | b"march" | b"iii" => 3,
        b"apr" | b"april" | b"iv" => 4,
        b"may" | b"v" => 5,
        b"jun" | b"june" | b"vi" => 6,
        b"jul" | b"july" | b"vii" => 7,
        b"aug" | b"august" | b"viii" => 8,
        b"sep" | b"sept" | b"september" | b"ix" => 9,
        b"oct" | b"october" | b"x" => 10,
        b"nov" | b"november" | b"xi" => 11,
        b"dec" | b"december" | b"xii" => 12,
        _ => 0,
    }
}

/// Everything the scan produced.
pub(crate) struct Scanned {
    pub time: Time,
    pub errors: Vec<Message>,
    pub warnings: Vec<Message>,
}

/// Scanner state (the C `Scanner`).
pub(super) struct Scanner<'a> {
    inp: &'a [u8],
    cur: usize,
    pub(super) tok: usize,
    pub(super) time: Time,
    pub(super) errors: Vec<Message>,
    pub(super) warnings: Vec<Message>,
}

/// Which part of the day a relative unit may reset (`TIMELIB_TIME_PART_*`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keep {
    Keep,
    DontKeep,
}

/// Outcome of an action that may bail out with `TIMELIB_ERROR`.
type Flow = Option<()>;

impl<'a> Scanner<'a> {
    /// A scanner over `input` with nothing parsed yet.
    pub(super) fn new(input: &'a [u8]) -> Scanner<'a> {
        Scanner {
            inp: input,
            cur: 0,
            tok: 0,
            time: Time::unset(),
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Hands over what was parsed.
    pub(super) fn finish(self) -> Scanned {
        Scanned {
            time: self.time,
            errors: self.errors,
            warnings: self.warnings,
        }
    }

    /// Byte of the input at `p`, `0` past the end.
    fn byte(&self, p: usize) -> u8 {
        self.inp.get(p).copied().unwrap_or(0)
    }

    /// Records an error at the current token.
    fn add_error(&mut self, message: &'static str) {
        let m = Message {
            position: self.tok,
            character: self.byte(self.tok),
            message,
        };
        self.errors.push(m);
    }

    /// Records a warning at the current token.
    fn add_warning(&mut self, message: &'static str) {
        let m = Message {
            position: self.tok,
            character: self.byte(self.tok),
            message,
        };
        self.warnings.push(m);
    }

    /// `TIMELIB_HAVE_TIME`: errors out on a second time specification.
    fn have_time(&mut self) -> Flow {
        if self.time.have_time != 0 {
            self.add_error("Double time specification");
            return None;
        }
        self.time.have_time = 1;
        self.time.h = 0;
        self.time.i = 0;
        self.time.s = 0;
        self.time.us = 0;
        Some(())
    }

    /// `TIMELIB_UNHAVE_TIME`.
    fn unhave_time(&mut self) {
        self.time.have_time = 0;
        self.time.h = 0;
        self.time.i = 0;
        self.time.s = 0;
        self.time.us = 0;
    }

    /// `TIMELIB_HAVE_DATE`: errors out on a second date specification.
    fn have_date(&mut self) -> Flow {
        if self.time.have_date {
            self.add_error("Double date specification");
            return None;
        }
        self.time.have_date = true;
        Some(())
    }

    /// `TIMELIB_UNHAVE_DATE`.
    fn unhave_date(&mut self) {
        self.time.have_date = false;
        self.time.d = 0;
        self.time.m = 0;
        self.time.y = 0;
    }

    /// `TIMELIB_HAVE_RELATIVE`.
    fn have_relative(&mut self) {
        self.time.have_relative = true;
    }

    /// `TIMELIB_HAVE_WEEKDAY_RELATIVE`.
    fn have_weekday_relative(&mut self) {
        self.time.have_relative = true;
        self.time.relative.have_weekday_relative = true;
    }

    /// `TIMELIB_HAVE_SPECIAL_RELATIVE`.
    fn have_special_relative(&mut self) {
        self.time.have_relative = true;
        self.time.relative.have_special_relative = true;
    }

    /// `TIMELIB_HAVE_TZ`: a second zone is a warning once, then an error.
    fn have_tz(&mut self) -> Flow {
        if self.time.have_zone != 0 {
            if self.time.have_zone > 1 {
                self.add_error("Double timezone specification");
            } else {
                self.add_warning("Double timezone specification");
            }
            self.time.have_zone += 1;
            return None;
        }
        self.time.have_zone += 1;
        Some(())
    }

    /// `timelib_get_nr_ex`: next digit run of at most `max` digits.
    pub(super) fn get_nr_ex(&mut self, p: &mut Ptr, max: usize) -> (i64, usize) {
        while !p.ch().is_ascii_digit() {
            if p.ch() == 0 {
                return (UNSET, 0);
            }
            p.inc();
        }
        let begin = p.p;
        let mut len = 0;
        while p.ch().is_ascii_digit() && len < max {
            p.inc();
            len += 1;
        }
        (strtoll(&p.b[begin..p.p], false).0, len)
    }

    /// `timelib_get_nr`.
    pub(super) fn get_nr(&mut self, p: &mut Ptr, max: usize) -> i64 {
        self.get_nr_ex(p, max).0
    }

    /// `timelib_skip_day_suffix`.
    pub(super) fn skip_day_suffix(&mut self, p: &mut Ptr) {
        if p.ch().is_ascii_whitespace() {
            return;
        }
        if p.starts_ci("nd") || p.starts_ci("rd") || p.starts_ci("st") || p.starts_ci("th") {
            p.p += 2;
        }
    }

    /// `timelib_get_frac_nr`: microseconds from a `.123` / `:123` fraction.
    fn get_frac_nr(&mut self, p: &mut Ptr) -> i64 {
        while p.ch() != b'.' && p.ch() != b':' && !p.ch().is_ascii_digit() {
            if p.ch() == 0 {
                return UNSET;
            }
            p.inc();
        }
        let begin = p.p;
        while p.ch() == b'.' || p.ch() == b':' || p.ch().is_ascii_digit() {
            p.inc();
        }
        let end = p.p;
        // strtod over the text after the leading separator.
        let text = &p.b[begin + 1..end];
        let mut n = 0;
        let mut seen_dot = false;
        while n < text.len() {
            let c = text[n];
            if c.is_ascii_digit() {
                n += 1;
            } else if c == b'.' && !seen_dot {
                seen_dot = true;
                n += 1;
            } else {
                break;
            }
        }
        let value: f64 = std::str::from_utf8(&text[..n])
            .ok()
            .and_then(|s| {
                let s = if s.ends_with('.') { &s[..s.len() - 1] } else { s };
                if s.is_empty() {
                    Some(0.0)
                } else {
                    s.parse().ok()
                }
            })
            .unwrap_or(0.0);
        (value * 10f64.powi(7 - (end - begin) as i32)) as i64
    }

    /// `timelib_get_signed_nr`: signed number of at most `max` digits (errors recorded).
    pub(super) fn get_signed_nr(&mut self, p: &mut Ptr, max: usize) -> i64 {
        while !p.ch().is_ascii_digit() && p.ch() != b'+' && p.ch() != b'-' {
            if p.ch() == 0 {
                self.add_error("Found unexpected data");
                return 0;
            }
            p.inc();
        }
        let mut neg = false;
        while p.ch() == b'+' || p.ch() == b'-' {
            if p.ch() == b'-' {
                neg = !neg;
            }
            p.inc();
        }
        while !p.ch().is_ascii_digit() {
            if p.ch() == 0 {
                self.add_error("Found unexpected data");
                return 0;
            }
            p.inc();
        }
        let begin = p.p;
        let mut len = 0;
        while p.ch().is_ascii_digit() && len < max {
            p.inc();
            len += 1;
        }
        let (v, overflow) = strtoll(&p.b[begin..p.p], neg);
        if overflow {
            self.add_error("Number out of range");
            return 0;
        }
        v
    }

    /// `timelib_get_relative_text`: ordinal word → (value, behavior).
    fn get_relative_text(&mut self, p: &mut Ptr, behavior: &mut i64) -> i64 {
        while matches!(p.ch(), b' ' | b'\t' | b'-' | b'/') {
            p.inc();
        }
        let begin = p.p;
        while p.ch().is_ascii_alphabetic() {
            p.inc();
        }
        match reltext_table(&p.b[begin..p.p]) {
            Some((v, b)) => {
                *behavior = b;
                v
            }
            None => 0,
        }
    }

    /// `timelib_lookup_month`.
    pub(super) fn lookup_month(&mut self, p: &mut Ptr) -> i64 {
        let begin = p.p;
        while p.ch().is_ascii_alphabetic() {
            p.inc();
        }
        month_table(&p.b[begin..p.p])
    }

    /// `timelib_get_month`.
    fn get_month(&mut self, p: &mut Ptr) -> i64 {
        while matches!(p.ch(), b' ' | b'\t' | b'-' | b'.' | b'/') {
            p.inc();
        }
        self.lookup_month(p)
    }

    /// `timelib_eat_spaces`: blanks, NBSP and NNBSP.
    pub(super) fn eat_spaces(&mut self, p: &mut Ptr) {
        loop {
            if p.ch() == b' ' || p.ch() == b'\t' {
                p.inc();
                continue;
            }
            if p.at(0) == 0xe2 && p.at(1) == 0x80 && p.at(2) == 0xaf {
                p.p += 3;
                continue;
            }
            if p.at(0) == 0xc2 && p.at(1) == 0xa0 {
                p.p += 2;
                continue;
            }
            break;
        }
    }

    /// `timelib_lookup_relunit`: reads the unit word and resolves it.
    pub(super) fn lookup_relunit(&mut self, p: &mut Ptr) -> Option<(Unit, i64)> {
        let begin = p.p;
        while !matches!(
            p.ch(),
            0 | b' ' | b',' | b'\t' | b';' | b':' | b'/' | b'.' | b'-' | b'(' | b')'
        ) {
            p.inc();
        }
        relunit_table(&p.b[begin..p.p])
    }

    /// `timelib_meridian`: hour adjustment of an am/pm marker.
    fn meridian(&mut self, p: &mut Ptr, h: i64) -> i64 {
        let mut retval = 0;
        while !matches!(p.ch(), b'A' | b'a' | b'P' | b'p' | 0) {
            p.inc();
        }
        if p.ch() == b'a' || p.ch() == b'A' {
            if h == 12 {
                retval = -12;
            }
        } else if h != 12 {
            retval = 12;
        }
        p.inc();
        if p.ch() == b'.' {
            p.inc();
        }
        if p.ch() == b'M' || p.ch() == b'm' {
            p.inc();
        }
        if p.ch() == b'.' {
            p.inc();
        }
        retval
    }

    /// `add_with_overflow`.
    fn add_rel(&mut self, which: fn(&mut Rel) -> &mut i64, amount: i64, mult: i64) {
        let delta = amount.wrapping_mul(mult);
        let cell = which(&mut self.time.relative);
        match cell.checked_add(delta) {
            Some(v) => *cell = v,
            None => {
                *cell = cell.wrapping_add(delta);
                self.add_error("Number out of range");
            }
        }
    }

    /// `timelib_set_relative`: applies "<amount> <unit>" at `p`.
    fn set_relative(&mut self, p: &mut Ptr, amount: i64, behavior: i64, keep: Keep) {
        let Some((unit, mult)) = self.lookup_relunit(p) else {
            return;
        };
        match unit {
            Unit::Micro => self.add_rel(|r| &mut r.us, amount, mult),
            Unit::Second => self.add_rel(|r| &mut r.s, amount, mult),
            Unit::Minute => self.add_rel(|r| &mut r.i, amount, mult),
            Unit::Hour => self.add_rel(|r| &mut r.h, amount, mult),
            Unit::Day => self.add_rel(|r| &mut r.d, amount, mult),
            Unit::Month => self.add_rel(|r| &mut r.m, amount, mult),
            Unit::Year => self.add_rel(|r| &mut r.y, amount, mult),
            Unit::Weekday => {
                self.have_weekday_relative();
                if keep != Keep::Keep {
                    self.unhave_time();
                }
                let weeks = if amount > 0 { amount - 1 } else { amount };
                let r = &mut self.time.relative;
                r.d = r.d.wrapping_add(weeks.wrapping_mul(7));
                r.weekday = mult;
                r.weekday_behavior = behavior;
            }
            Unit::Special => {
                self.have_special_relative();
                if keep != Keep::Keep {
                    self.unhave_time();
                }
                let r = &mut self.time.relative;
                r.special_type = mult as u32;
                r.special_amount = amount;
            }
        }
    }

    /// `timelib_parse_tz_cor`: numeric correction text → (seconds, not_found).
    fn parse_tz_cor(&mut self, p: &mut Ptr) -> (i64, bool) {
        let begin = p.p;
        while p.ch().is_ascii_digit() || p.ch() == b':' {
            p.inc();
        }
        let b = &p.b[begin..p.p];
        let s = |a: i64| a * 3600;
        let m = |a: i64| a * 60;
        match b.len() {
            1 | 2 => (s(strtol_digits(b)), false),
            3 | 4 => {
                if b[1] == b':' {
                    (s(strtol_digits(b)) + m(strtol_digits(&b[2..])), false)
                } else if b[2] == b':' {
                    (s(strtol_digits(b)) + m(strtol_digits(&b[3..])), false)
                } else {
                    let t = strtol_digits(b);
                    (s(t / 100) + m(t % 100), false)
                }
            }
            5 => {
                if b[2] != b':' {
                    return (0, true);
                }
                (s(strtol_digits(b)) + m(strtol_digits(&b[3..])), false)
            }
            6 => {
                let t = strtol_digits(b);
                (s(t / 10000) + m((t / 100) % 100) + (t % 100), false)
            }
            8 => {
                if b[2] != b':' || b[5] != b':' {
                    return (0, true);
                }
                (
                    s(strtol_digits(b)) + m(strtol_digits(&b[3..])) + strtol_digits(&b[6..]),
                    false,
                )
            }
            _ => (0, true),
        }
    }

    /// `timelib_parse_zone`: returns `(z, tz_not_found)` and updates the zone fields of the time.
    pub(super) fn parse_zone(&mut self, p: &mut Ptr) -> (i64, bool) {
        let mut paren_count = 0;
        while matches!(p.ch(), b' ' | b'\t' | b'(') {
            if p.ch() == b'(' {
                paren_count += 1;
            }
            p.inc();
        }
        if p.at(0) == b'G' && p.at(1) == b'M' && p.at(2) == b'T' && matches!(p.at(3), b'+' | b'-') {
            p.p += 3;
        }
        let retval;
        let not_found;
        if p.ch() == b'+' || p.ch() == b'-' {
            let neg = p.ch() == b'-';
            p.inc();
            self.time.is_localtime = true;
            self.time.zone_type = ZONE_OFFSET;
            self.time.dst = 0;
            let (v, nf) = self.parse_tz_cor(p);
            not_found = nf;
            retval = if neg { -v } else { v };
        } else {
            self.time.is_localtime = true;
            let begin = p.p;
            while p.ch().is_ascii_alphanumeric() || matches!(p.ch(), b'/' | b'_' | b'-' | b'+') {
                p.inc();
            }
            let word = String::from_utf8_lossy(&p.b[begin..p.p]).into_owned();
            let mut found = 0;
            let mut offset = 0;
            // MAX_ABBR_LEN is _POSIX_TZNAME_MAX (6).
            if word.len() < 6 {
                if let Some((off, dst)) = zone::lookup_abbr(&word) {
                    offset = off;
                    self.time.dst = dst;
                    self.time.zone_type = ZONE_ABBR;
                    self.time.tz_abbr = Some(word.to_ascii_uppercase());
                    found = 1;
                }
            }
            if found == 0 || word == "UTC" {
                if let Some(name) = zone::lookup_id(&word) {
                    self.time.tz_info = Some(ZoneRef::Id(name.to_string()));
                    self.time.zone_type = ZONE_ID;
                    found += 1;
                }
            }
            not_found = found == 0;
            retval = offset;
        }
        while paren_count > 0 && p.ch() == b')' {
            p.inc();
            paren_count -= 1;
        }
        (retval, not_found)
    }

    /// Parses an optional trailing zone and records the "not found" error.
    fn zone_tail(&mut self, p: &mut Ptr) {
        let (z, nf) = self.parse_zone(p);
        self.time.z = z;
        if nf {
            self.add_error("The timezone could not be found in the database");
        }
    }

    /// `TIMELIB_PROCESS_YEAR`: two-digit year pivot.
    pub(super) fn process_year(y: &mut i64, len: usize) {
        if *y == UNSET || len >= 4 {
            return;
        }
        if *y < 100 {
            *y += if *y < 70 { 2000 } else { 1900 };
        }
    }

    /// Runs the action of the winning rule over the matched text.
    fn action(&mut self, rule: Rule, text: Vec<u8>) {
        let mut p = Ptr { b: text, p: 0 };
        let _ = self.run(rule, &mut p);
    }

    /// The `parse_date.re` actions, one arm per rule.
    fn run(&mut self, rule: Rule, p: &mut Ptr) -> Flow {
        match rule {
            Rule::Yesterday => {
                self.have_relative();
                self.unhave_time();
                self.time.relative.d = -1;
            }
            Rule::Now => {}
            Rule::Noon => {
                self.unhave_time();
                self.have_time()?;
                self.time.h = 12;
            }
            Rule::MidnightToday => self.unhave_time(),
            Rule::Tomorrow => {
                self.have_relative();
                self.unhave_time();
                self.time.relative.d = 1;
            }
            Rule::Timestamp => {
                self.have_relative();
                self.unhave_date();
                self.unhave_time();
                self.have_tz()?;
                let i = self.get_signed_nr(p, 24);
                self.time.y = 1970;
                self.time.m = 1;
                self.time.d = 1;
                self.time.h = 0;
                self.time.i = 0;
                self.time.s = 0;
                self.time.us = 0;
                self.time.relative.s = self.time.relative.s.wrapping_add(i);
                self.time.is_localtime = true;
                self.time.zone_type = ZONE_OFFSET;
                self.time.z = 0;
                self.time.dst = 0;
            }
            Rule::TimestampMs => {
                self.have_relative();
                self.unhave_date();
                self.unhave_time();
                self.have_tz()?;
                let is_negative = p.at(1) == b'-';
                let i = self.get_signed_nr(p, 24);
                let before = p.p;
                let mut us = self.get_signed_nr(p, 6);
                us = (us as f64 * 10f64.powi(7 - (p.p - before) as i32)) as i64;
                if is_negative {
                    us = -us;
                }
                self.time.y = 1970;
                self.time.m = 1;
                self.time.d = 1;
                self.time.h = 0;
                self.time.i = 0;
                self.time.s = 0;
                self.time.us = 0;
                self.time.relative.s = self.time.relative.s.wrapping_add(i);
                self.time.relative.us = us;
                self.time.is_localtime = true;
                self.time.zone_type = ZONE_OFFSET;
                self.time.z = 0;
                self.time.dst = 0;
            }
            Rule::FirstLastDayOf => {
                self.have_relative();
                self.time.relative.first_last_day_of = if p.ch() == b'l' || p.ch() == b'L' {
                    LAST_DAY_OF_MONTH
                } else {
                    FIRST_DAY_OF_MONTH
                };
            }
            Rule::BackFrontOf => {
                self.unhave_time();
                self.have_time()?;
                if p.ch() == b'b' {
                    self.time.h = self.get_nr(p, 2);
                    self.time.i = 15;
                } else {
                    self.time.h = self.get_nr(p, 2) - 1;
                    self.time.i = 45;
                }
                if p.ch() != 0 {
                    self.eat_spaces(p);
                    let h = self.time.h;
                    self.time.h += self.meridian(p, h);
                }
            }
            Rule::WeekdayOf => {
                let mut behavior = 0;
                self.have_relative();
                self.have_special_relative();
                let i = self.get_relative_text(p, &mut behavior);
                self.eat_spaces(p);
                if i > 0 {
                    self.time.relative.special_type = SPECIAL_DAY_OF_WEEK_IN_MONTH;
                    self.set_relative(p, i, 1, Keep::DontKeep);
                } else {
                    self.time.relative.special_type = SPECIAL_LAST_DAY_OF_WEEK_IN_MONTH;
                    self.set_relative(p, i, behavior, Keep::DontKeep);
                }
            }
            Rule::Time12 => {
                self.have_time()?;
                self.time.h = self.get_nr(p, 2);
                if p.ch() == b':' || p.ch() == b'.' {
                    self.time.i = self.get_nr(p, 2);
                    if p.ch() == b':' || p.ch() == b'.' {
                        self.time.s = self.get_nr(p, 2);
                    }
                }
                self.eat_spaces(p);
                let h = self.time.h;
                self.time.h += self.meridian(p, h);
            }
            Rule::MsSqlTime => {
                self.have_time()?;
                self.time.h = self.get_nr(p, 2);
                self.time.i = self.get_nr(p, 2);
                if p.ch() == b':' || p.ch() == b'.' {
                    self.time.s = self.get_nr(p, 2);
                    if p.ch() == b':' || p.ch() == b'.' {
                        self.time.us = self.get_frac_nr(p);
                    }
                }
                self.eat_spaces(p);
                let h = self.time.h;
                self.time.h += self.meridian(p, h);
            }
            Rule::Time24 => {
                self.have_time()?;
                self.time.h = self.get_nr(p, 2);
                if p.ch() == b':' || p.ch() == b'.' {
                    self.time.i = self.get_nr(p, 2);
                    if p.ch() == b':' || p.ch() == b'.' {
                        self.time.s = self.get_nr(p, 2);
                        if p.ch() == b'.' {
                            self.time.us = self.get_frac_nr(p);
                        }
                    }
                }
                if p.ch() != 0 {
                    self.zone_tail(p);
                }
            }
            Rule::GnuNoColon => match self.time.have_time {
                0 => {
                    self.time.h = self.get_nr(p, 2);
                    self.time.i = self.get_nr(p, 2);
                    self.time.s = 0;
                    self.time.have_time += 1;
                }
                1 => {
                    self.time.y = self.get_nr(p, 4);
                    self.time.have_time += 1;
                }
                _ => {
                    self.add_error("Double time specification");
                    return None;
                }
            },
            Rule::Iso8601NoColon => {
                self.have_time()?;
                self.time.h = self.get_nr(p, 2);
                self.time.i = self.get_nr(p, 2);
                self.time.s = self.get_nr(p, 2);
                if p.ch() != 0 {
                    self.zone_tail(p);
                }
            }
            Rule::American => {
                self.have_date()?;
                self.time.m = self.get_nr(p, 2);
                self.time.d = self.get_nr(p, 2);
                if p.ch() == b'/' {
                    let (y, len) = self.get_nr_ex(p, 4);
                    self.time.y = y;
                    Self::process_year(&mut self.time.y, len);
                }
            }
            Rule::Iso8601Date4 => {
                self.have_date()?;
                self.time.y = self.get_signed_nr(p, 4);
                self.time.m = self.get_nr(p, 2);
                self.time.d = self.get_nr(p, 2);
            }
            Rule::Iso8601Date2 => {
                self.have_date()?;
                let (y, len) = self.get_nr_ex(p, 4);
                self.time.y = y;
                self.time.m = self.get_nr(p, 2);
                self.time.d = self.get_nr(p, 2);
                Self::process_year(&mut self.time.y, len);
            }
            Rule::Iso8601DateX => {
                self.have_date()?;
                self.time.y = self.get_signed_nr(p, 19);
                self.time.m = self.get_nr(p, 2);
                self.time.d = self.get_nr(p, 2);
            }
            Rule::GnuDateShorter => {
                self.have_date()?;
                let (y, len) = self.get_nr_ex(p, 4);
                self.time.y = y;
                self.time.m = self.get_nr(p, 2);
                self.time.d = 1;
                Self::process_year(&mut self.time.y, len);
            }
            Rule::GnuDateShort => {
                self.have_date()?;
                let (y, len) = self.get_nr_ex(p, 4);
                self.time.y = y;
                self.time.m = self.get_nr(p, 2);
                self.time.d = self.get_nr(p, 2);
                Self::process_year(&mut self.time.y, len);
            }
            Rule::DateFull => {
                self.have_date()?;
                self.time.d = self.get_nr(p, 2);
                self.skip_day_suffix(p);
                self.time.m = self.get_month(p);
                let (y, len) = self.get_nr_ex(p, 4);
                self.time.y = y;
                Self::process_year(&mut self.time.y, len);
            }
            Rule::PointedDate4 => {
                self.have_date()?;
                self.time.d = self.get_nr(p, 2);
                self.time.m = self.get_nr(p, 2);
                self.time.y = self.get_nr(p, 4);
            }
            Rule::PointedDate2 => {
                self.have_date()?;
                self.time.d = self.get_nr(p, 2);
                self.time.m = self.get_nr(p, 2);
                let (y, len) = self.get_nr_ex(p, 2);
                self.time.y = y;
                Self::process_year(&mut self.time.y, len);
            }
            Rule::DateNoDay => {
                self.have_date()?;
                self.time.m = self.get_month(p);
                let (y, len) = self.get_nr_ex(p, 4);
                self.time.y = y;
                self.time.d = 1;
                Self::process_year(&mut self.time.y, len);
            }
            Rule::DateNoDayRev => {
                self.have_date()?;
                let (y, len) = self.get_nr_ex(p, 4);
                self.time.y = y;
                self.time.m = self.get_month(p);
                self.time.d = 1;
                Self::process_year(&mut self.time.y, len);
            }
            Rule::DateTextual => {
                self.have_date()?;
                self.time.m = self.get_month(p);
                self.time.d = self.get_nr(p, 2);
                let (y, len) = self.get_nr_ex(p, 4);
                self.time.y = y;
                Self::process_year(&mut self.time.y, len);
            }
            Rule::DateNoYearRev => {
                self.have_date()?;
                self.time.d = self.get_nr(p, 2);
                self.skip_day_suffix(p);
                self.time.m = self.get_month(p);
            }
            Rule::DateNoColon => {
                self.have_date()?;
                self.time.y = self.get_nr(p, 4);
                self.time.m = self.get_nr(p, 2);
                self.time.d = self.get_nr(p, 2);
            }
            Rule::XmlRpcSoap => {
                self.have_time()?;
                self.have_date()?;
                self.time.y = self.get_nr(p, 4);
                self.time.m = self.get_nr(p, 2);
                self.time.d = self.get_nr(p, 2);
                self.time.h = self.get_nr(p, 2);
                self.time.i = self.get_nr(p, 2);
                self.time.s = self.get_nr(p, 2);
                if p.ch() == b'.' {
                    self.time.us = self.get_frac_nr(p);
                    if p.ch() != 0 {
                        self.zone_tail(p);
                    }
                }
            }
            Rule::PgYearDay => {
                self.have_date()?;
                let (y, len) = self.get_nr_ex(p, 4);
                self.time.y = y;
                self.time.d = self.get_nr(p, 3);
                self.time.m = 1;
                Self::process_year(&mut self.time.y, len);
            }
            Rule::IsoWeekDay => {
                self.have_date()?;
                self.have_relative();
                self.time.y = self.get_nr(p, 4);
                let w = self.get_nr(p, 2);
                let d = self.get_nr(p, 1);
                self.time.m = 1;
                self.time.d = 1;
                self.time.relative.d = daynr_from_weeknr(self.time.y, w, d);
            }
            Rule::IsoWeek => {
                self.have_date()?;
                self.have_relative();
                self.time.y = self.get_nr(p, 4);
                let w = self.get_nr(p, 2);
                self.time.m = 1;
                self.time.d = 1;
                self.time.relative.d = daynr_from_weeknr(self.time.y, w, 1);
            }
            Rule::PgTextShort => {
                self.have_date()?;
                self.time.m = self.get_month(p);
                self.time.d = self.get_nr(p, 2);
                let (y, len) = self.get_nr_ex(p, 4);
                self.time.y = y;
                Self::process_year(&mut self.time.y, len);
            }
            Rule::PgTextReverse => {
                self.have_date()?;
                let (y, len) = self.get_nr_ex(p, 4);
                self.time.y = y;
                self.time.m = self.get_month(p);
                self.time.d = self.get_nr(p, 2);
                Self::process_year(&mut self.time.y, len);
            }
            Rule::Clf => {
                self.have_time()?;
                self.have_date()?;
                self.time.d = self.get_nr(p, 2);
                self.time.m = self.get_month(p);
                self.time.y = self.get_nr(p, 4);
                self.time.h = self.get_nr(p, 2);
                self.time.i = self.get_nr(p, 2);
                self.time.s = self.get_nr(p, 2);
                self.eat_spaces(p);
                self.zone_tail(p);
            }
            Rule::Year4 => {
                self.time.y = self.get_nr(p, 4);
            }
            Rule::Ago => {
                let r = &mut self.time.relative;
                r.y = r.y.wrapping_neg();
                r.m = r.m.wrapping_neg();
                r.d = r.d.wrapping_neg();
                r.h = r.h.wrapping_neg();
                r.i = r.i.wrapping_neg();
                r.s = r.s.wrapping_neg();
                r.weekday = r.weekday.wrapping_neg();
                if r.weekday == 0 {
                    r.weekday = -7;
                }
                if r.have_special_relative && r.special_type == SPECIAL_WEEKDAY {
                    r.special_amount = r.special_amount.wrapping_neg();
                }
            }
            Rule::DayText => {
                self.have_relative();
                self.have_weekday_relative();
                self.unhave_time();
                if let Some((_, mult)) = self.lookup_relunit(p) {
                    self.time.relative.weekday = mult;
                }
                if self.time.relative.weekday_behavior != 2 {
                    self.time.relative.weekday_behavior = 1;
                }
            }
            Rule::RelativeTextWeek => {
                let mut behavior = 0;
                self.have_relative();
                let mut guard = 0;
                while p.ch() != 0 && guard < 8 {
                    guard += 1;
                    let i = self.get_relative_text(p, &mut behavior);
                    self.eat_spaces(p);
                    self.set_relative(p, i, behavior, Keep::DontKeep);
                    self.time.relative.weekday_behavior = 2;
                    // to handle the format weekday + last/this/next week
                    if !self.time.relative.have_weekday_relative {
                        self.have_weekday_relative();
                        self.time.relative.weekday = 1;
                    }
                }
            }
            Rule::RelativeText => {
                let mut behavior = 0;
                self.have_relative();
                let mut guard = 0;
                while p.ch() != 0 && guard < 8 {
                    guard += 1;
                    let i = self.get_relative_text(p, &mut behavior);
                    self.eat_spaces(p);
                    self.set_relative(p, i, behavior, Keep::DontKeep);
                }
            }
            Rule::MonthText => {
                self.have_date()?;
                self.time.m = self.lookup_month(p);
            }
            Rule::TzCorrection => {
                self.have_tz()?;
                self.eat_spaces(p);
                self.zone_tail(p);
            }
            Rule::ShortDateWithTime12 => {
                self.have_date()?;
                self.time.m = self.get_month(p);
                self.time.d = self.get_nr(p, 2);
                self.have_time()?;
                self.time.h = self.get_nr(p, 2);
                self.time.i = self.get_nr(p, 2);
                if p.ch() == b':' || p.ch() == b'.' {
                    self.time.s = self.get_nr(p, 2);
                    if p.ch() == b'.' {
                        self.time.us = self.get_frac_nr(p);
                    }
                }
                let h = self.time.h;
                self.time.h += self.meridian(p, h);
            }
            Rule::ShortDateWithTime => {
                self.have_date()?;
                self.time.m = self.get_month(p);
                self.time.d = self.get_nr(p, 2);
                self.have_time()?;
                self.time.h = self.get_nr(p, 2);
                self.time.i = self.get_nr(p, 2);
                if p.ch() == b':' {
                    self.time.s = self.get_nr(p, 2);
                    if p.ch() == b'.' {
                        self.time.us = self.get_frac_nr(p);
                    }
                }
                if p.ch() != 0 {
                    self.zone_tail(p);
                }
            }
            Rule::Relative => {
                self.have_relative();
                let mut guard = 0;
                while p.ch() != 0 && guard < 8 {
                    guard += 1;
                    let i = self.get_signed_nr(p, 24);
                    self.eat_spaces(p);
                    self.set_relative(p, i, 1, Keep::Keep);
                }
            }
            Rule::Punct | Rule::Space | Rule::NulNl => {}
            Rule::Any => self.add_error("Unexpected character"),
        }
        Some(())
    }
}

/// Scans `input` (already trimmed, non-empty) into a `Time` plus its messages.
pub(crate) fn scan(input: &[u8]) -> Scanned {
    let mut s = Scanner::new(input);
    let table = rules();
    while s.cur < input.len() {
        s.tok = s.cur;
        let best = longest_rule(input, s.cur);
        let (end, idx) = best.unwrap_or((s.cur + 1, table.len() - 1));
        s.cur = end;
        let rule = table[idx].rule;
        // The matched text as a C string: the real input plus NUL padding.
        let mut text = Vec::with_capacity(end - s.tok);
        for k in s.tok..end {
            text.push(s.byte(k));
        }
        s.action(rule, text);
    }
    // timelib's last scan consumes the terminating NUL and starts over, so the two checks
    // below report one past it.
    s.tok = input.len() + 1;
    // do funky checking whether the parsed time was valid time
    if s.time.have_time != 0 && !valid_time(s.time.h, s.time.i, s.time.s) {
        s.add_warning("The parsed time was invalid");
    }
    if s.time.have_date && !valid_date(s.time.y, s.time.m, s.time.d) {
        s.add_warning("The parsed date was invalid");
    }
    s.finish()
}
