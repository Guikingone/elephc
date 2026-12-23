//! Purpose:
//! The `DateTime` half of the timelib port: `php_date_initialize` (construction) and
//! `php_date_modify`, answered over one text request so the runtime needs a single bridge entry.
//!
//! Called from:
//! - `crate::abi::elephc_date_resolve`, reached by the synthetic `DateTime`/`DateTimeImmutable`
//!   constructor and `modify()` through the internal `__elephc_date_resolve` builtin.
//!
//! Key details:
//! - Request: `mode \x01 zonekind \x01 seconds \x01 micros \x01 zone \x01 input`; `mode` is `C`
//!   (construct), `M` (modify), `T` (setTime),
//!   `D` (setDate), `P`/`F` (`date_parse`, `date_parse_from_format`, answered by `super::record`) or `I` (the DST flag of a fixed zone, answered in `seconds`). `zonekind` is `0` (the default zone name), `1` (an explicit tz
//!   identifier) or `2` (an explicit fixed offset or abbreviation). `input` is last and may hold
//!   any byte.
//! - Answer: `ok \x01 seconds \x01 micros \x01 zone \x01 fixed \x01 warnings \x01 errors \x01
//!   message`, where `warnings`/`errors` are `position \x02 text` pairs joined by `\x02` and
//!   `message` is php's exception text (last, so it may hold any byte).

use super::calc;
use super::model::*;
use super::zone::{self, Zone};
use std::time::{SystemTime, UNIX_EPOCH};

/// The zone a `DateTime` object lives in.
enum ObjectZone {
    /// A tz identifier (or libc's default when the name is unknown).
    Id(ZoneRef),
    /// A fixed offset from UTC.
    Offset(i64),
    /// An abbreviation: standard offset, DST flag and upper-case spelling.
    Abbr(i64, i64, String),
}

/// Parses `+HH:MM[:SS]` (the spelling `getName()` gives an offset zone).
fn parse_offset(name: &str) -> Option<i64> {
    let sign = match name.bytes().next()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let mut seconds = 0i64;
    let mut scale = 3600;
    for part in name[1..].split(':') {
        seconds += part.parse::<i64>().ok()?.checked_mul(scale)?;
        scale /= 60;
    }
    Some(sign * seconds)
}

/// Builds the zone of a `DateTimeZone` argument or a stored object zone.
fn object_zone(kind: u8, name: &str) -> ObjectZone {
    // An offset name is never a timezone identifier, so it means a fixed offset whichever
    // kind the object's `DateTimeZone` was classified as.
    if let Some(offset) = parse_offset(name) {
        return ObjectZone::Offset(offset);
    }
    if kind == 2 {
        if let Some((offset, dst)) = zone::lookup_abbr(name) {
            return ObjectZone::Abbr(offset, dst, name.to_ascii_uppercase());
        }
    }
    ObjectZone::Id(match zone::lookup_id(name) {
        Some(id) => ZoneRef::Id(id.to_string()),
        None => ZoneRef::Default,
    })
}

/// `timelib_unixtime2local` for any zone kind, carrying `us`.
fn local_time(sec: i64, us: i64, zone: &ObjectZone) -> Time {
    let (offset, dst) = match zone {
        ObjectZone::Id(zone_ref) => {
            let info = Zone::load(zone_ref).info(sec);
            (info.offset, info.is_dst as i64)
        }
        ObjectZone::Offset(z) => (*z, 0),
        ObjectZone::Abbr(z, dst, _) => (*z + dst * 3600, *dst),
    };
    let local = sec.wrapping_add(offset);
    let rem = local.rem_euclid(86_400);
    let (y, m, d) = calc::date_from_epoch_days(local.div_euclid(86_400));
    let mut t = Time::unset();
    (t.y, t.m, t.d) = (y, m, d);
    (t.h, t.i, t.s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    t.us = us;
    t.sse = sec;
    t.dst = dst;
    t.is_localtime = true;
    // `timelib_unixtime2local` marks the zone as known, which is what lets
    // `do_adjust_timezone` keep the object's DST flag inside a repeated hour.
    t.have_zone = 1;
    match zone {
        ObjectZone::Id(zone_ref) => {
            t.zone_type = ZONE_ID;
            t.tz_info = Some(zone_ref.clone());
            t.z = offset;
        }
        ObjectZone::Offset(z) => {
            t.zone_type = ZONE_OFFSET;
            t.z = *z;
        }
        ObjectZone::Abbr(z, _, abbr) => {
            t.zone_type = ZONE_ABBR;
            t.z = *z;
            t.tz_abbr = Some(abbr.clone());
        }
    }
    t
}

/// php's `getTimezone()->getName()` and fixed-zone flag for a resolved time.
fn zone_name(t: &Time, default_name: &str) -> (String, bool) {
    match t.zone_type {
        ZONE_OFFSET => {
            let abs = t.z.unsigned_abs();
            let mut name = format!(
                "{}{:02}:{:02}",
                if t.z < 0 { '-' } else { '+' },
                abs / 3600,
                abs % 3600 / 60
            );
            if abs % 60 != 0 {
                name.push_str(&format!(":{:02}", abs % 60));
            }
            (name, true)
        }
        ZONE_ABBR => (t.tz_abbr.clone().unwrap_or_default().to_ascii_uppercase(), true),
        _ => match &t.tz_info {
            Some(ZoneRef::Id(id)) => (id.clone(), false),
            _ => (default_name.to_string(), false),
        },
    }
}

/// Serializes scanner messages as `position \x02 text` pairs.
pub(super) fn diagnostics(messages: &[Message]) -> String {
    messages
        .iter()
        .map(|m| format!("{}\x02{}", m.position, m.message))
        .collect::<Vec<_>>()
        .join("\x02")
}

/// Builds the answer record.
fn answer(parsed: &super::Parsed, state: Option<(i64, i64, String, bool)>, message: &[u8]) -> Vec<u8> {
    let (ok, (sec, us, name, fixed)) = match state {
        Some(state) => (1, state),
        None => (0, (0, 0, String::new(), false)),
    };
    let mut out = format!(
        "{ok}\x01{sec}\x01{us}\x01{name}\x01{}\x01{}\x01{}\x01",
        fixed as u8,
        diagnostics(&parsed.warnings),
        diagnostics(&parsed.errors),
    )
    .into_bytes();
    out.extend_from_slice(message);
    out
}

/// The current instant as `(seconds, microseconds)`.
fn clock() -> (i64, i64) {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => (d.as_secs() as i64, d.subsec_micros() as i64),
        Err(_) => (zone::now(), 0),
    }
}

/// `php_date_initialize` with `now` as the current instant.
fn construct(input: &[u8], kind: u8, name: &str, now: (i64, i64)) -> Vec<u8> {
    let input: &[u8] = if input.is_empty() { b"now" } else { input };
    let mut parsed = super::parse(input);
    if let Some(first) = parsed.errors.first() {
        let message = super::format_failure(input, first);
        return answer(&parsed, None, &message);
    }
    let zone = match (&parsed.time.tz_info, kind) {
        (Some(zone_ref), 0) => ObjectZone::Id(zone_ref.clone()),
        _ => object_zone(kind, name),
    };
    let current = local_time(now.0, now.1, &zone);
    let mut time = current.clone();
    if input != b"now" {
        time = parsed.time.clone();
        calc::fill_holes(&mut time, &current);
        let tzi = match &zone {
            ObjectZone::Id(zone_ref) => Some(zone_ref.clone()),
            _ => None,
        };
        calc::update_ts(&mut time, &tzi);
    }
    let (zone_label, fixed) = zone_name(&time, name);
    parsed.errors.clear();
    answer(&parsed, Some((time.sse, time.us, zone_label, fixed)), b"")
}

/// `php_date_modify` applied to the object at `sec`/`us` in its zone.
fn modify(input: &[u8], kind: u8, name: &str, sec: i64, us: i64) -> Vec<u8> {
    // php scans an empty modifier too and reports "Empty string".
    let parsed = super::parse(input);
    if let Some(first) = parsed.errors.first() {
        let message = super::format_failure(input, first);
        return answer(&parsed, None, &message);
    }
    let zone = object_zone(kind, name);
    let mut time = local_time(sec, us, &zone);
    let other = &parsed.time;
    time.relative = other.relative.clone();
    time.have_relative = other.have_relative;
    for (target, value) in [(&mut time.y, other.y), (&mut time.m, other.m), (&mut time.d, other.d)] {
        if value != UNSET {
            *target = value;
        }
    }
    if other.h != UNSET {
        time.h = other.h;
        time.i = if other.i != UNSET { other.i } else { 0 };
        time.s = if other.i != UNSET && other.s != UNSET { other.s } else { 0 };
    }
    if other.us != UNSET {
        time.us = other.us;
    }
    // A "@<ts>" modification moves the object to UTC.
    if (other.y, other.m, other.d, other.h, other.i, other.s, other.us) == (1970, 1, 1, 0, 0, 0, 0)
        && other.have_zone != 0
        && other.zone_type == ZONE_OFFSET
        && other.z == 0
        && other.dst == 0
    {
        time.zone_type = ZONE_OFFSET;
        time.tz_info = None;
        time.z = 0;
        time.dst = 0;
    }
    calc::update_ts(&mut time, &None);
    let (zone_label, fixed) = zone_name(&time, name);
    answer(&parsed, Some((time.sse, time.us, zone_label, fixed)), b"")
}

/// `setTime()` (`T`, input `h:i:s:us`) and `setDate()` (`D`, input `y:m:d`): php writes the
/// fields into the object's own time and runs `timelib_update_ts`, so the DST flag carries over.
fn set_fields(mode: u8, input: &[u8], kind: u8, name: &str, sec: i64, us: i64) -> Vec<u8> {
    let zone = object_zone(kind, name);
    let mut time = local_time(sec, us, &zone);
    let text = String::from_utf8_lossy(input);
    let mut values = text.split(':').map(|v| v.parse::<i64>().unwrap_or(0));
    let mut next = || values.next().unwrap_or(0);
    if mode == b'T' {
        (time.h, time.i, time.s, time.us) = (next(), next(), next(), next());
    } else {
        (time.y, time.m, time.d) = (next(), next(), next());
    }
    calc::update_ts(&mut time, &None);
    let (zone_label, fixed) = zone_name(&time, name);
    answer(&super::parse(b"now"), Some((time.sse, time.us, zone_label, fixed)), b"")
}

/// Answers one request (see the module preamble). A malformed request yields an empty answer.
pub fn answer_request(request: &[u8]) -> Vec<u8> {
    let mut fields = request.splitn(6, |&c| c == 1);
    let mut next = || fields.next().unwrap_or_default();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let mode = next();
    let kind = text(next()).parse::<u8>().unwrap_or(0);
    let sec = text(next()).parse::<i64>().unwrap_or(0);
    let us = text(next()).parse::<i64>().unwrap_or(0);
    let name = text(next());
    let input = next();
    match mode {
        b"C" => construct(input, kind, &name, clock()),
        b"M" => modify(input, kind, &name, sec, us),
        // `format('I')` of a fixed zone: the abbreviation's DST flag, 0 for an offset.
        b"I" => {
            let dst = zone::lookup_abbr(&name).map_or(0, |(_, dst)| dst);
            answer(&super::parse(b"now"), Some((dst, 0, name.clone(), true)), b"")
        }
        // `date_parse()` and `date_parse_from_format()`; for `F` the zone field holds the
        // byte length of the format that leads the input.
        b"P" => super::record::parsed(input),
        b"F" => super::record::parsed_from_format(input, name.parse().unwrap_or(0)),
        b"T" | b"D" => set_fields(mode[0], input, kind, &name, sec, us),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Splits an answer record into its eight fields.
    fn fields(answer: Vec<u8>) -> Vec<String> {
        answer
            .splitn(8, |&c| c == 1)
            .map(|f| String::from_utf8_lossy(f).into_owned())
            .collect()
    }

    /// An offset name is a fixed offset whichever zone kind the caller classified it as.
    #[test]
    fn offset_names_are_fixed_offsets_for_every_kind() {
        for kind in ["1", "2"] {
            let request = format!("C\x01{kind}\x010\x010\x01+02:00\x011970-01-02 00:00");
            let out = fields(answer_request(request.as_bytes()));
            assert_eq!(out[..5], ["1", "79200", "0", "+02:00", "1"], "kind {kind}");
        }
    }

    /// Inside the repeated hour `modify()` and `setTime()` keep the side the object was on.
    #[test]
    fn repeated_hour_keeps_the_objects_dst_flag() {
        // 2025-10-25 00:00 and 2025-10-26 05:00 in Europe/Paris: before and after the change.
        let (summer, winter) = (1_761_343_200, 1_761_451_200);
        let ask = |request: String| fields(answer_request(request.as_bytes()))[1].clone();
        assert_eq!(ask(format!("M\x011\x01{summer}\x010\x01Europe/Paris\x012025-10-26 02:30")), "1761438600");
        assert_eq!(ask(format!("M\x011\x01{winter}\x010\x01Europe/Paris\x012025-10-26 02:30")), "1761442200");
        assert_eq!(ask(format!("T\x011\x01{winter}\x010\x01Europe/Paris\x012:30:0:0")), "1761442200");
    }

    /// Blank input is accepted like "now"; only the empty string fails, and only for `modify()`
    /// (the constructor reads it as "now").
    #[test]
    fn blank_input_parses_and_empty_modify_fails() {
        for request in [&b"C\x010\x010\x010\x01UTC\x01 \t"[..], b"M\x011\x015\x010\x01UTC\x01 "] {
            assert_eq!(fields(answer_request(request))[0], "1");
        }
    }

    /// The end-of-parse warnings sit one past the terminating NUL, as in timelib.
    #[test]
    fn end_of_parse_warnings_are_positioned_past_the_input() {
        let out = fields(answer_request(b"C\x010\x010\x010\x01UTC\x012021-02-30"));
        assert_eq!(out[5], "11\x02The parsed date was invalid");
    }

    /// `@ts` moves a modified object to UTC, and a failed modify reports php's message.
    #[test]
    fn modify_resets_the_zone_for_timestamps_and_reports_errors() {
        let out = fields(answer_request(b"M\x011\x010\x010\x01+02:00\x01@86400"));
        assert_eq!(out[..5], ["1", "86400", "0", "+00:00", "1"]);
        let out = fields(answer_request(b"M\x011\x015\x017\x01UTC\x01"));
        assert_eq!(out[0], "0");
        assert_eq!(out[6], "0\x02Empty string");
        assert_eq!(out[7], "Failed to parse time string () at position 0 ( ): Empty string");
    }
}
