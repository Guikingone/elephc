//! Purpose:
//! Time-zone access for the timelib port: the abbreviation lookup used by the scanner, the
//! tz-identifier lookup, and offset queries for either the process default zone (through libc,
//! exactly like `date()`) or an explicit tz identifier (through the baked IANA transition table).
//!
//! Called from:
//! - `super::scan` (abbreviation and identifier resolution while tokenizing).
//! - `super::calc` (offset resolution while turning a broken-down time into a timestamp).
//!
//! Key details:
//! - The default zone is whatever libc's `TZ` currently says, so `date_default_timezone_set`
//!   (which drives `putenv` + `tzset`) stays the single source of truth for local time.
//! - Explicit identifiers use the transition table baked from PHP, so they never touch `TZ`.
//!   Past the table's last row (2037) the final offset is held, unlike PHP's POSIX-rule tail.

use super::model::ZoneRef;
use std::collections::HashMap;
use std::os::raw::{c_char, c_long};
use std::sync::OnceLock;

/// `struct tm` as laid out by both glibc/musl and Darwin libc.
#[repr(C)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
    gmtoff: c_long,
    zone: *const c_char,
}

extern "C" {
    fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    fn time(t: *mut i64) -> i64;
    fn getenv(name: *const c_char) -> *const c_char;
}

/// Current Unix time from libc.
pub(crate) fn now() -> i64 {
    // SAFETY: `time(NULL)` has no preconditions.
    unsafe { time(std::ptr::null_mut()) }
}

/// Whether libc's current `TZ` is literally UTC, which has no transitions.
pub(crate) fn default_is_utc() -> bool {
    // SAFETY: the name is NUL-terminated; the value is compared before any call can move it.
    unsafe {
        let value = getenv(b"TZ\0".as_ptr().cast());
        !value.is_null() && std::ffi::CStr::from_ptr(value).to_bytes() == b"UTC"
    }
}

/// One transition row: effective timestamp, offset from UTC, DST flag.
#[derive(Clone, Copy)]
pub(crate) struct Row {
    ts: i64,
    offset: i64,
    dst: bool,
}

/// A zone ready for offset queries.
pub(crate) enum Zone {
    /// libc's current `TZ`.
    Libc,
    /// Transition rows of a baked identifier.
    Rows(Vec<Row>),
}

/// Offset information at one instant.
#[derive(Clone, Copy)]
pub(crate) struct Info {
    pub offset: i64,
    pub is_dst: bool,
}

impl Zone {
    /// Prepares `zone` for queries (parsing the baked rows once for an identifier).
    pub(crate) fn load(zone: &ZoneRef) -> Zone {
        match zone {
            ZoneRef::Default => Zone::Libc,
            ZoneRef::Id(name) => match crate::zone_transitions(name) {
                Some(rows) => Zone::Rows(
                    rows.iter()
                        .map(|r| Row {
                            ts: r.ts,
                            offset: r.offset,
                            dst: r.isdst,
                        })
                        .collect(),
                ),
                // The abbreviation-zones carry no data: treat them as UTC.
                None => Zone::Rows(vec![Row {
                    ts: i64::MIN,
                    offset: 0,
                    dst: false,
                }]),
            },
        }
    }

    /// Offset and DST flag in effect at `ts`.
    pub(crate) fn info(&self, ts: i64) -> Info {
        match self {
            Zone::Libc => libc_info(ts),
            Zone::Rows(rows) => {
                let (r, _) = row_at_projected(rows, ts);
                Info {
                    offset: r.offset,
                    is_dst: r.dst,
                }
            }
        }
    }

    /// Timestamp of the latest transition at or before `ts`, or `i64::MIN` when none is known.
    pub(crate) fn transition(&self, ts: i64) -> i64 {
        match self {
            Zone::Rows(rows) => {
                let (r, shift) = row_at_projected(rows, ts);
                if r.ts == i64::MIN {
                    i64::MIN
                } else {
                    r.ts.saturating_add(shift)
                }
            }
            Zone::Libc => libc_transition(ts),
        }
    }
}

/// The row governing `ts`.
fn row_at(rows: &[Row], ts: i64) -> Row {
    let idx = rows.partition_point(|r| r.ts <= ts);
    rows[idx.saturating_sub(1)]
}

/// The row governing `ts`, projecting instants past the baked table (which ends in 2037) onto a
/// year of 2010..=2037 with the same calendar (leap-ness and January-1 weekday) for zones that
/// still switch daylight saving there: weekday-anchored rules behave identically in such years.
/// Returns the row and the shift (seconds) to add to its timestamp to express it at `ts`'s date.
fn row_at_projected(rows: &[Row], ts: i64) -> (Row, i64) {
    let last = rows[rows.len() - 1];
    // 2030-01-01: a zone whose final row is later than that still follows a recurring rule.
    if ts > last.ts && last.ts >= 1_893_456_000 {
        let (year, _, _) = super::calc::date_from_epoch_days(ts.div_euclid(86_400));
        let jan1 = |y: i64| {
            let mut t = super::model::Time::unset();
            t.y = y;
            t.m = 1;
            t.d = 1;
            super::calc::epoch_days_from_time(&t)
        };
        let leap = super::calc::is_leap(year);
        let wd = super::calc::day_of_week(year, 1, 1);
        for cand in (2010..=2037).rev() {
            if super::calc::is_leap(cand) == leap && super::calc::day_of_week(cand, 1, 1) == wd {
                let shift = (jan1(year).wrapping_sub(jan1(cand))).wrapping_mul(86_400);
                return (row_at(rows, ts.wrapping_sub(shift)), shift);
            }
        }
    }
    (row_at(rows, ts), 0)
}

/// libc offset at `ts` (UTC fallback when libc cannot represent it).
fn libc_info(ts: i64) -> Info {
    let mut tm = std::mem::MaybeUninit::<Tm>::zeroed();
    // SAFETY: `tm` is a valid out buffer; `localtime_r` is thread-safe and reads `TZ` only.
    let ok = unsafe { !localtime_r(&ts, tm.as_mut_ptr()).is_null() };
    if !ok {
        return Info {
            offset: 0,
            is_dst: false,
        };
    }
    // SAFETY: initialized by the successful call.
    let tm = unsafe { tm.assume_init() };
    Info {
        offset: tm.gmtoff as i64,
        is_dst: tm.isdst > 0,
    }
}

/// Finds the latest libc transition at or before `ts` by scanning back day by day for a change
/// of (offset, dst) and bisecting it down to the second; `i64::MIN` when none within ~13 months.
fn libc_transition(ts: i64) -> i64 {
    let here = libc_info(ts);
    let same = |t: i64| {
        let i = libc_info(t);
        i.offset == here.offset && i.is_dst == here.is_dst
    };
    let mut hi = ts;
    let mut lo = ts;
    let mut found = false;
    for _ in 0..400 {
        lo = lo.saturating_sub(86_400);
        if !same(lo) {
            found = true;
            break;
        }
        hi = lo;
    }
    if !found {
        return i64::MIN;
    }
    // Invariant: `lo` differs from `here`, `hi` equals it.
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if same(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    hi
}

/// Lowercased-name → canonical-name index over the baked identifier table.
fn id_index() -> &'static HashMap<String, &'static str> {
    static IDX: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    IDX.get_or_init(|| {
        crate::zone_names()
            .map(|n| (n.to_ascii_lowercase(), n))
            .collect()
    })
}

/// Case-insensitive tz identifier lookup returning the canonical spelling.
pub(crate) fn lookup_id(name: &str) -> Option<&'static str> {
    id_index().get(&name.to_ascii_lowercase()).copied()
}

/// Abbreviation lookup: `(utc_offset_without_dst, dst_flag)` of the first table row for `word`
/// (`utc` and `gmt` are special-cased like timelib's `abbr_search`).
pub(crate) fn lookup_abbr(word: &str) -> Option<(i64, i64)> {
    let w = word.to_ascii_lowercase();
    if w == "utc" || w == "gmt" {
        return Some((0, 0));
    }
    for (abbr, rows) in crate::abbreviations() {
        if *abbr == w {
            let r = rows.first()?;
            let dst = r.dst as i64;
            return Some((r.offset - dst * 3600, dst));
        }
    }
    None
}
