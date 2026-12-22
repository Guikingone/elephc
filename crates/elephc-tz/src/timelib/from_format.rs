//! Purpose:
//! The port of `timelib_parse_from_format` (`parse_date.re`), which backs
//! `date_parse_from_format()`.
//!
//! Called from:
//! - `super::record` (the `date_parse_from_format` request).
//!
//! Key details:
//! - Reuses the scanner's pointer helpers, so a zone, month or meridian reads exactly as in
//!   `strtotime()`. Messages carry the position of the cursor in the input, not of a token.
//! - php's format map has no ISO week specifiers, so that part of timelib is not ported.

use super::calc::{date_from_epoch_days, do_normalize, valid_date, valid_time};
use super::model::*;
use super::scan::{Ptr, Scanned, Scanner};

/// `add_pbf_error` / `add_pbf_warning`: a message at byte `position` of `input`.
fn message(input: &[u8], position: usize, text: &'static str) -> Message {
    Message {
        position,
        character: input.get(position).copied().unwrap_or(0),
        message: text,
    }
}

/// `timelib_meridian_with_check`: the hour adjustment of a complete am/pm marker.
fn meridian(p: &mut Ptr, h: i64) -> i64 {
    while !matches!(p.ch(), b'A' | b'a' | b'P' | b'p' | 0) {
        p.inc();
    }
    let mut adjust = 0;
    match p.ch() {
        0 => return UNSET,
        b'a' | b'A' if h == 12 => adjust = -12,
        b'p' | b'P' if h != 12 => adjust = 12,
        _ => {}
    }
    p.inc();
    if p.ch() == b'.' {
        p.inc();
        if !matches!(p.ch(), b'm' | b'M') {
            return UNSET;
        }
        p.inc();
        if p.ch() != b'.' {
            return UNSET;
        }
        p.inc();
    } else if matches!(p.ch(), b'm' | b'M') {
        p.inc();
    } else {
        return UNSET;
    }
    adjust
}

/// Characters the `#` specifier and `*` treat as separators.
fn is_separator(c: u8) -> bool {
    b";:/.,-()".contains(&c)
}

/// The `!` specifier: every field back to the Unix epoch.
fn reset_fields(t: &mut Time) {
    (t.y, t.m, t.d) = (1970, 1, 1);
    (t.h, t.i, t.s, t.us) = (0, 0, 0, 0);
    t.tz_info = None;
}

/// The `|` specifier: unset fields back to the Unix epoch.
fn reset_unset_fields(t: &mut Time) {
    for (field, value) in [
        (&mut t.y, 1970),
        (&mut t.m, 1),
        (&mut t.d, 1),
        (&mut t.h, 0),
        (&mut t.i, 0),
        (&mut t.s, 0),
        (&mut t.us, 0),
    ] {
        if *field == UNSET {
            *field = value;
        }
    }
}

/// Scales a fraction of `digits` digits to `width` digits.
fn scale(value: i64, digits: usize, width: u32) -> i64 {
    value.wrapping_mul(10i64.pow(width.saturating_sub(digits as u32)))
}

/// `timelib_parse_from_format(format, input)`.
pub(crate) fn parse_from_format(format: &[u8], input: &[u8]) -> Scanned {
    let mut s = Scanner::new(input);
    let mut p = Ptr::new(input);
    let at = |k: usize| format.get(k).copied().unwrap_or(0);
    let mut f = 0;
    let mut allow_extra = false;

    while at(f) != 0 && p.ch() != 0 {
        let begin = p.p;
        s.tok = begin;
        let spec = at(f);
        // `TIMELIB_CHECK_NUMBER` / `TIMELIB_CHECK_SIGNED_NUMBER`.
        let numeric = b"djzmnyYhgHGisuv".contains(&spec);
        let signed = b"xXU".contains(&spec);
        if (numeric && !p.ch().is_ascii_digit())
            || (signed && !p.ch().is_ascii_digit() && !matches!(p.ch(), b'+' | b'-'))
        {
            s.errors.push(message(input, begin, "Unexpected data found."));
        }
        macro_rules! fail {
            ($text:expr) => {
                s.errors.push(message(input, begin, $text))
            };
        }
        match spec {
            b'D' | b'l' => match s.lookup_relunit(&mut p) {
                Some((_, weekday)) => {
                    s.time.have_relative = true;
                    s.time.relative.have_weekday_relative = true;
                    s.time.relative.weekday = weekday;
                    s.time.relative.weekday_behavior = 1;
                }
                None => fail!("A textual day could not be found"),
            },
            b'd' | b'j' => {
                s.time.d = s.get_nr(&mut p, 2);
                if s.time.d == UNSET {
                    fail!("A two digit day could not be found");
                } else {
                    s.time.have_date = true;
                }
            }
            b'S' => s.skip_day_suffix(&mut p),
            b'z' => {
                if s.time.y == UNSET {
                    fail!("A 'day of year' can only come after a year has been found");
                }
                let day = s.get_nr(&mut p, 3);
                if day == UNSET {
                    fail!("A three digit day-of-year could not be found");
                } else if s.time.y != UNSET {
                    s.time.have_date = true;
                    s.time.m = 1;
                    s.time.d = day + 1;
                    do_normalize(&mut s.time);
                }
            }
            b'm' | b'n' => {
                s.time.m = s.get_nr(&mut p, 2);
                if s.time.m == UNSET {
                    fail!("A two digit month could not be found");
                } else {
                    s.time.have_date = true;
                }
            }
            b'M' | b'F' => {
                let month = s.lookup_month(&mut p);
                if month == 0 {
                    fail!("A textual month could not be found");
                } else {
                    s.time.have_date = true;
                    s.time.m = month;
                }
            }
            b'y' => {
                let (year, len) = s.get_nr_ex(&mut p, 2);
                s.time.y = year;
                if year == UNSET {
                    fail!("A two digit year could not be found");
                } else {
                    s.time.have_date = true;
                    Scanner::process_year(&mut s.time.y, len);
                }
            }
            b'Y' => {
                s.time.y = s.get_nr(&mut p, 4);
                if s.time.y == UNSET {
                    fail!("A four digit year could not be found");
                } else {
                    s.time.have_date = true;
                }
            }
            b'x' | b'X' => {
                s.time.y = s.get_signed_nr(&mut p, 19);
                if s.time.y == UNSET {
                    fail!("An expanded digit year could not be found");
                } else {
                    s.time.have_date = true;
                }
            }
            b'g' | b'h' => {
                s.time.h = s.get_nr(&mut p, 2);
                if s.time.h == UNSET {
                    fail!("A two digit hour could not be found");
                } else if s.time.h > 12 {
                    fail!("Hour cannot be higher than 12");
                } else {
                    s.time.have_time = 1;
                }
            }
            b'G' | b'H' => {
                s.time.h = s.get_nr(&mut p, 2);
                if s.time.h == UNSET {
                    fail!("A two digit hour could not be found");
                } else {
                    s.time.have_time = 1;
                }
            }
            b'a' | b'A' => {
                if s.time.h == UNSET {
                    fail!("Meridian can only come after an hour has been found");
                }
                let adjust = meridian(&mut p, s.time.h);
                if adjust == UNSET {
                    fail!("A meridian could not be found");
                } else {
                    s.time.have_time = 1;
                    if s.time.h != UNSET {
                        s.time.h += adjust;
                    }
                }
            }
            b'i' => {
                let (minute, len) = s.get_nr_ex(&mut p, 2);
                if minute == UNSET || len != 2 {
                    fail!("A two digit minute could not be found");
                } else {
                    s.time.have_time = 1;
                    s.time.i = minute;
                }
            }
            b's' => {
                let (second, len) = s.get_nr_ex(&mut p, 2);
                if second == UNSET || len != 2 {
                    fail!("A two digit second could not be found");
                } else {
                    s.time.have_time = 1;
                    s.time.s = second;
                }
            }
            b'u' => {
                let (value, len) = s.get_nr_ex(&mut p, 6);
                if value == UNSET || len < 1 {
                    fail!("A six digit microsecond could not be found");
                } else {
                    s.time.us = scale(value, p.p - begin, 6);
                }
            }
            b'v' => {
                let (value, len) = s.get_nr_ex(&mut p, 3);
                if value == UNSET || len < 1 {
                    fail!("A three digit millisecond could not be found");
                } else {
                    s.time.us = scale(value, p.p - begin, 3).wrapping_mul(1000);
                }
            }
            b' ' => s.eat_spaces(&mut p),
            b'U' => {
                let seconds = s.get_signed_nr(&mut p, 24);
                s.time.have_zone = 1;
                s.time.sse = seconds;
                s.time.is_localtime = true;
                s.time.zone_type = ZONE_OFFSET;
                s.time.z = 0;
                s.time.dst = 0;
                let rem = seconds.rem_euclid(86_400);
                (s.time.y, s.time.m, s.time.d) = date_from_epoch_days(seconds.div_euclid(86_400));
                (s.time.h, s.time.i, s.time.s) = (rem / 3600, rem % 3600 / 60, rem % 60);
            }
            b'#' => {
                if is_separator(p.ch()) {
                    p.inc();
                } else {
                    fail!("The separation symbol ([;:/.,-]) could not be found");
                }
            }
            c if is_separator(c) => {
                if p.ch() == c {
                    p.inc();
                } else {
                    fail!("The separation symbol could not be found");
                }
            }
            b'!' => reset_fields(&mut s.time),
            b'|' => reset_unset_fields(&mut s.time),
            b'?' => p.inc(),
            b'\\' => {
                if at(f + 1) == 0 {
                    fail!("Escaped character expected");
                } else {
                    f += 1;
                    if p.ch() == at(f) {
                        p.inc();
                    } else {
                        fail!("The escaped character could not be found");
                    }
                }
            }
            b'*' => {
                p.inc();
                while p.ch() != 0 && !b" \t.,:;/-0123456789".contains(&p.ch()) {
                    p.inc();
                }
            }
            b'+' => allow_extra = true,
            b'e' | b'P' | b'p' | b'T' | b'O' => {
                let (z, not_found) = s.parse_zone(&mut p);
                s.time.z = z;
                if not_found {
                    fail!("The timezone could not be found in the database");
                } else {
                    s.time.have_zone = 1;
                }
            }
            c => {
                if p.ch() != c {
                    fail!("The format separator does not match");
                }
                p.inc();
            }
        }
        f += 1;
    }
    let end = p.p;
    if p.ch() != 0 {
        if allow_extra {
            s.warnings.push(message(input, end, "Trailing data"));
        } else {
            s.errors.push(message(input, end, "Trailing data"));
        }
    }
    // Trailing reset specifiers are valid.
    while at(f) != 0 {
        match at(f) {
            b'!' => reset_fields(&mut s.time),
            b'|' => reset_unset_fields(&mut s.time),
            b'+' => {}
            _ => {
                s.errors.push(message(input, end, "Not enough data available to satisfy format"));
                break;
            }
        }
        f += 1;
    }
    let t = &mut s.time;
    if t.h != UNSET || t.i != UNSET || t.s != UNSET || t.us != UNSET {
        for field in [&mut t.h, &mut t.i, &mut t.s, &mut t.us] {
            if *field == UNSET {
                *field = 0;
            }
        }
    }
    if t.h != UNSET && t.i != UNSET && t.s != UNSET && !valid_time(t.h, t.i, t.s) {
        s.warnings.push(message(input, end, "The parsed time was invalid"));
    }
    if t.y != UNSET && t.m != UNSET && t.d != UNSET && !valid_date(t.y, t.m, t.d) {
        s.warnings.push(message(input, end, "The parsed date was invalid"));
    }
    s.finish()
}
