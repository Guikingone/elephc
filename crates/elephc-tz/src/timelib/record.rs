//! Purpose:
//! Serializes a parsed (not resolved) date for `date_parse()` and `date_parse_from_format()`.
//!
//! Called from:
//! - `super::object::answer_request` for the `P` and `F` request modes.
//!
//! Key details:
//! - 25 fields separated by `\x01`, in the order `DateTime::__elephc_parse_record` reads them:
//!   year, month, day, hour, minute, second, microseconds, warnings, errors, is_localtime,
//!   zone_type, zone, is_dst, tz_abbr, tz_id, has_relative, then the relative year, month, day,
//!   hour, minute, second, weekday, weekdays and first/last-day-of. An unset value is empty.

use super::model::*;
use super::object::diagnostics;

/// `value`, or the empty string when timelib left it unset.
fn field(value: i64) -> String {
    if value == UNSET {
        String::new()
    } else {
        value.to_string()
    }
}

/// Builds the record of one parse.
fn record(t: &Time, warnings: &[Message], errors: &[Message]) -> Vec<u8> {
    let r = &t.relative;
    let tz_id = match &t.tz_info {
        Some(ZoneRef::Id(id)) => id.clone(),
        _ => String::new(),
    };
    let fields = [
        field(t.y),
        field(t.m),
        field(t.d),
        field(t.h),
        field(t.i),
        field(t.s),
        field(t.us),
        diagnostics(warnings),
        diagnostics(errors),
        (t.is_localtime as u8).to_string(),
        t.zone_type.to_string(),
        field(t.z),
        ((t.dst != 0) as u8).to_string(),
        t.tz_abbr.clone().unwrap_or_default(),
        tz_id,
        (t.have_relative as u8).to_string(),
        r.y.to_string(),
        r.m.to_string(),
        r.d.to_string(),
        r.h.to_string(),
        r.i.to_string(),
        r.s.to_string(),
        if r.have_weekday_relative { r.weekday.to_string() } else { String::new() },
        if r.have_special_relative && r.special_type == SPECIAL_WEEKDAY {
            r.special_amount.to_string()
        } else {
            String::new()
        },
        r.first_last_day_of.to_string(),
    ];
    fields.join("\x01").into_bytes()
}

/// `date_parse()`.
pub(super) fn parsed(input: &[u8]) -> Vec<u8> {
    let parsed = super::parse(input);
    record(&parsed.time, &parsed.warnings, &parsed.errors)
}

/// `date_parse_from_format()`; `request` is the format (`split` bytes) followed by the date.
pub(super) fn parsed_from_format(request: &[u8], split: usize) -> Vec<u8> {
    let (format, input) = request.split_at(split.min(request.len()));
    let scanned = super::from_format::parse_from_format(format, input);
    record(&scanned.time, &scanned.warnings, &scanned.errors)
}
