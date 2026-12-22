//! Purpose:
//! A Rust port of php's date-string grammar (timelib's `parse_date.re` scanner plus the
//! relative-time application of `tm2unixtime.c`), exposed as `strtotime` and as the exact
//! "Failed to parse time string" diagnostic of `DateTime::__construct`.
//!
//! Called from:
//! - `crate::abi` (the `elephc_strtotime*` C entry points used by `__rt_strtotime`).
//! - `cargo test -p elephc-tz` (the rlib) for the php-validated tables.
//!
//! Key details:
//! - One implementation backs `strtotime`, `DateTime::__construct`, `date_create` and
//!   `DateTime::modify`: they all reach it through `__rt_strtotime`.
//! - `parse` mirrors `timelib_strtotime`; `resolve` mirrors `timelib_fill_holes` +
//!   `timelib_update_ts` as called by php's `strtotime()`.

#[macro_use]
mod re;
mod calc;
mod dfa;
mod from_format;
mod model;
mod object;
mod record;
mod rules;
mod scan;
mod zone;
#[cfg(test)]
mod tests;

pub use model::Message;
pub use object::answer_request;
use model::{Time, ZoneRef};

/// Outcome of `parse`.
pub(crate) struct Parsed {
    pub time: Time,
    pub errors: Vec<Message>,
    pub warnings: Vec<Message>,
}

/// `timelib_strtotime`: trims, tokenizes and validates `input`.
pub(crate) fn parse(input: &[u8]) -> Parsed {
    let mut start = 0;
    let mut end = input.len();
    // Like timelib, the trimming always leaves one character: only the empty string is
    // "Empty string", an all-blank one parses to nothing.
    while start + 1 < end && is_space(input[start]) {
        start += 1;
    }
    while end > start + 1 && is_space(input[end - 1]) {
        end -= 1;
    }
    let trimmed = &input[start..end];
    if trimmed.is_empty() {
        let mut t = Time::unset();
        t.is_localtime = false;
        return Parsed {
            time: t,
            errors: vec![Message {
                position: 0,
                character: 0,
                message: "Empty string",
            }],
            warnings: Vec::new(),
        };
    }
    let scanned = scan::scan(trimmed);
    Parsed {
        time: scanned.time,
        errors: scanned.errors,
        warnings: scanned.warnings,
    }
}

/// C `isspace` in the "C" locale.
fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// php's `strtotime($input, $base)` in `zone` (`ZoneRef::Default` is the libc default zone).
/// `Err` carries the parse errors (empty input is `Err` with the "Empty string" error).
pub(crate) fn resolve(input: &[u8], base: i64, zone: &ZoneRef) -> Result<i64, Vec<Message>> {
    let parsed = parse(input);
    if !parsed.errors.is_empty() {
        return Err(parsed.errors);
    }
    let mut t = parsed.time;
    let now = calc::unixtime2local(base, zone);
    calc::fill_holes(&mut t, &now);
    calc::update_ts(&mut t, &Some(zone.clone()));
    Ok(t.sse)
}

/// `strtotime($input, $base)` against the process default zone; `None` is php's `false`.
pub fn strtotime(input: &[u8], base: Option<i64>) -> Option<i64> {
    strtotime_known(input, base, zone::default_is_utc())
}

/// [`strtotime`] for a caller that already knows whether the default zone is UTC: the compiled
/// runtime records it when the zone is set, which spares a `getenv` on every call.
pub(crate) fn strtotime_known(input: &[u8], base: Option<i64>, default_is_utc: bool) -> Option<i64> {
    if input.is_empty() {
        return None;
    }
    let base = base.unwrap_or_else(zone::now);
    // "now" is the base itself in UTC (php's default zone). Elsewhere the full path is needed:
    // in the repeated hour after a fall-back php can answer the other occurrence of the base.
    if input.eq_ignore_ascii_case(b"now") && default_is_utc {
        return Some(base);
    }
    resolve(input, base, &ZoneRef::Default).ok()
}

/// `strtotime($input, $base)` in the tz identifier `zone` (test and embedding helper).
pub fn strtotime_in(input: &[u8], base: i64, zone: &str) -> Option<i64> {
    if input.is_empty() {
        return None;
    }
    let canonical = zone::lookup_id(zone)?;
    resolve(input, base, &ZoneRef::Id(canonical.to_string())).ok()
}

/// The first parse error of `input` as `(position, character, message)`, or `None` when php
/// would accept the string. An empty string maps to `"now"` like `php_date_initialize`.
pub fn first_error(input: &[u8]) -> Option<Message> {
    let input: &[u8] = if input.is_empty() { b"now" } else { input };
    parse(input).errors.into_iter().next()
}

/// php's exact `DateTime::__construct` message for the first parse error of `input`:
/// `Failed to parse time string (%s) at position %d (%c): %s`.
pub fn failed_to_parse_message(input: &[u8]) -> Option<Vec<u8>> {
    let e = first_error(input)?;
    Some(format_failure(input, &e))
}

/// Formats one parse error of `input` the way php's `DateTime` does.
fn format_failure(input: &[u8], e: &Message) -> Vec<u8> {
    let shown: &[u8] = &input[..input.iter().position(|&c| c == 0).unwrap_or(input.len())];
    let mut out = b"Failed to parse time string (".to_vec();
    out.extend_from_slice(shown);
    out.extend_from_slice(b") at position ");
    out.extend_from_slice(e.position.to_string().as_bytes());
    out.extend_from_slice(b" (");
    out.push(if e.character != 0 { e.character } else { b' ' });
    out.extend_from_slice(b"): ");
    out.extend_from_slice(e.message.as_bytes());
    out
}
