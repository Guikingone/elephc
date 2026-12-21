//! Purpose:
//! Unit tests of the timelib port, validated against `php -n` output captured with a fixed
//! timezone and base timestamp.
//!
//! Called from:
//! - `cargo test -p elephc-tz`.
//!
//! Key details:
//! - Tests resolve in explicit tz identifiers (baked rows), never touching libc's `TZ`.

use super::*;

/// Base 2023-11-14 22:13:20 UTC (a Tuesday).
const BASE: i64 = 1_700_000_000;

/// Smoke test of the formats named in the bug report.
#[test]
fn reported_formats() {
    let t = |s: &str| strtotime_in(s.as_bytes(), BASE, "UTC");
    assert_eq!(t("monday next week"), Some(1700438400));
    assert_eq!(t("saturday this week"), Some(1700265600));
    assert_eq!(t("last day of february"), Some(1677542400));
    assert_eq!(t("last day of february 2021"), Some(1614470400));
    assert_eq!(t("first day of january"), Some(1672531200));
    assert_eq!(t("first monday of january 2022"), Some(1641168000));
    assert_eq!(t("february"), Some(1676332800));
    assert_eq!(t("feb"), Some(1676332800));
    assert_eq!(t("garbage"), None);
}

#[path = "cases.rs"]
mod cases;

/// Runs the whole generated table: every string must resolve exactly as php did.
#[test]
fn php_table() {
    let mut failures = Vec::new();
    for (input, base, zone, expected) in cases::CASES {
        let got = strtotime_in(input.as_bytes(), *base, zone);
        if got != *expected {
            failures.push(format!("{input:?} @{base} {zone}: php {expected:?}, got {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{} mismatches:\n{}", failures.len(), failures.join("\n"));
}

/// Every string php's `DateTime::__construct` rejects yields php's exact message, and every
/// string it accepts yields none.
#[test]
fn php_error_messages() {
    let mut failures = Vec::new();
    for (input, _, _, _) in cases::CASES.iter().filter(|c| c.2 == "UTC") {
        let expected = cases::ERRORS.iter().find(|e| e.0 == *input).map(|e| e.1);
        let got = failed_to_parse_message(input.as_bytes()).map(|v| String::from_utf8_lossy(&v).into_owned());
        if got.as_deref() != expected {
            failures.push(format!("{input:?}: php {expected:?}, got {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{} mismatches:\n{}", failures.len(), failures.join("\n"));
}

extern "C" {
    fn setenv(name: *const std::os::raw::c_char, value: *const std::os::raw::c_char, overwrite: i32) -> i32;
    fn tzset();
}

/// Serializes the tests that change libc's process-wide `TZ`.
static TZ_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The default-zone path (libc `TZ`, what `date_default_timezone_set` drives) agrees with php for
/// every table row of the same zone, including the daylight-saving boundary rows.
#[test]
fn default_zone_matches_php_table() {
    let _guard = TZ_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut failures = Vec::new();
    for zone in ["Europe/Paris", "America/New_York"] {
        // SAFETY: serialized by TZ_LOCK; the strings are NUL-terminated literals.
        unsafe {
            setenv(c"TZ".as_ptr(), std::ffi::CString::new(zone).unwrap().as_ptr(), 1);
            tzset();
        }
        for (input, base, _z, expected) in cases::CASES.iter().filter(|c| c.2 == zone) {
            let got = strtotime(input.as_bytes(), Some(*base));
            if got != *expected {
                failures.push(format!("{input:?} @{base} {zone}: php {expected:?}, got {got:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{} mismatches:\n{}", failures.len(), failures.join("\n"));
}

/// The table is not silently empty.
#[test]
fn table_is_large() {
    assert!(cases::CASES.len() > 3500);
    assert!(cases::ERRORS.len() > 100);
}

/// The lazily determinized DFA agrees with the combinator evaluator (longest match, earliest rule
/// on ties, NUL-padding reach) at every position of every corpus string.
#[test]
fn dfa_matches_the_combinator_oracle() {
    let corpus = include_str!("../../data/strtotime/corpus.txt");
    let table = super::rules::rules();
    let mut checked = 0;
    for line in corpus.lines().filter(|l| !l.is_empty()) {
        let inp = line.as_bytes();
        for pos in 0..inp.len() {
            let mut best: Option<(usize, usize)> = None;
            for (idx, e) in table.iter().enumerate() {
                if let Some(end) = super::re::longest(&e.re, inp, pos) {
                    if end > pos && best.map_or(true, |(b, _)| end > b) {
                        best = Some((end, idx));
                    }
                }
            }
            assert_eq!(super::dfa::longest_rule(inp, pos), best, "{line:?} at {pos}");
            checked += 1;
        }
    }
    assert!(checked > 5000);
}
