//! Purpose:
//! The calculator half of the timelib port: calendar helpers, `timelib_fill_holes`, the
//! relative-time application (`do_adjust_relative`, `do_adjust_special*`, the weekday logic,
//! `first/last day of`, `first/last <weekday> of`) and the local-time → timestamp conversion with
//! timelib's exact gap/overlap resolution (`do_adjust_timezone`).
//!
//! Called from:
//! - `super::strtotime` (and through it the C ABI) after the scanner has produced a `Time`.
//!
//! Key details:
//! - Every function mirrors the C of `tm2unixtime.c`, `dow.c` and `parse_date.re`'s fill-holes;
//!   arithmetic on untrusted values wraps instead of panicking.
//! - A zone is resolved through `super::zone`: libc for the default zone, baked rows for ids.

use super::model::*;
use super::zone::Zone;

const DAYS_PER_ERA: i64 = 146_097;
const YEARS_PER_ERA: i64 = 400;
const DAYS_PER_YEAR: i64 = 365;
const HINNANT_EPOCH_SHIFT: i64 = 719_468;
const SECS_PER_DAY: i64 = 86_400;

/// Gregorian leap-year test.
pub(crate) fn is_leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

/// Non-negative modulo.
fn positive_mod(x: i64, y: i64) -> i64 {
    let t = x % y;
    if t < 0 {
        t + y
    } else {
        t
    }
}

/// `timelib_day_of_week`: 0 = Sunday.
pub(crate) fn day_of_week(y: i64, m: i64, d: i64) -> i64 {
    const COMMON: [i64; 13] = [-1, 0, 3, 3, 6, 1, 4, 6, 2, 5, 0, 3, 5];
    const LEAP: [i64; 13] = [-1, 6, 2, 3, 6, 1, 4, 6, 2, 5, 0, 3, 5];
    let c1 = 6 - positive_mod(positive_mod(y, 400) / 100, 4) * 2;
    let y1 = positive_mod(y, 100);
    let mi = m.clamp(0, 12) as usize;
    let m1 = if is_leap(y) { LEAP[mi] } else { COMMON[mi] };
    positive_mod(
        c1.wrapping_add(y1)
            .wrapping_add(m1)
            .wrapping_add(y1 / 4)
            .wrapping_add(d),
        7,
    )
}

/// `timelib_daynr_from_weeknr`.
pub(crate) fn daynr_from_weeknr(iy: i64, iw: i64, id: i64) -> i64 {
    let dow = day_of_week(iy, 1, 1);
    let day = 0 - if dow > 4 { dow - 7 } else { dow };
    day.wrapping_add(iw.wrapping_sub(1).wrapping_mul(7)).wrapping_add(id)
}

/// `timelib_valid_time`.
pub(crate) fn valid_time(h: i64, i: i64, s: i64) -> bool {
    !(h < 0 || h > 23 || i < 0 || i > 59 || s < 0 || s > 59)
}

/// `timelib_days_in_month` (month must be 1..=12).
fn days_in_month_of(y: i64, m: i64) -> i64 {
    const COMMON: [i64; 13] = [0, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    const LEAP: [i64; 13] = [0, 31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if is_leap(y) {
        LEAP[m as usize]
    } else {
        COMMON[m as usize]
    }
}

/// `timelib_valid_date`.
pub(crate) fn valid_date(y: i64, m: i64, d: i64) -> bool {
    !(m < 1 || m > 12 || d < 1 || d > days_in_month_of(y, m))
}

/// `do_range_limit`.
fn range_limit(start: i64, end: i64, adj: i64, a: &mut i64, b: &mut i64) {
    if *a < start {
        let a_plus_1 = a.wrapping_add(1);
        *b = b.wrapping_sub((start.wrapping_sub(a_plus_1)) / adj + 1);
        *a = a.wrapping_add(adj.wrapping_mul((start.wrapping_sub(a_plus_1)) / adj));
        *a = a.wrapping_add(adj);
    }
    if *a >= end {
        *b = b.wrapping_add(*a / adj);
        *a = a.wrapping_sub(adj.wrapping_mul(*a / adj));
    }
}

/// `do_range_limit_days`: one pass of day/month carrying; true when something moved.
fn range_limit_days(y: &mut i64, m: &mut i64, d: &mut i64) -> bool {
    let mut retval = false;
    if *d >= DAYS_PER_ERA || *d <= -DAYS_PER_ERA {
        *y = y.wrapping_add(YEARS_PER_ERA.wrapping_mul(*d / DAYS_PER_ERA));
        *d -= DAYS_PER_ERA * (*d / DAYS_PER_ERA);
    }
    range_limit(1, 13, 12, m, y);
    while *d <= 0 && *m > 0 {
        let mut previous_month = *m - 1;
        let previous_year;
        if previous_month < 1 {
            previous_month += 12;
            previous_year = y.wrapping_sub(1);
        } else {
            previous_year = *y;
        }
        *d += days_in_month_of(previous_year, previous_month);
        *m -= 1;
        retval = true;
    }
    while *d > 0 && *m <= 12 && *d > days_in_month_of(*y, (*m).max(1)) {
        *d -= days_in_month_of(*y, (*m).max(1));
        *m += 1;
        retval = true;
    }
    retval
}

/// `timelib_date_from_epoch_days`.
pub(crate) fn date_from_epoch_days(epoch_days: i64) -> (i64, i64, i64) {
    let days = epoch_days.wrapping_add(HINNANT_EPOCH_SHIFT);
    let era = (if days >= 0 { days } else { days - DAYS_PER_ERA + 1 }) / DAYS_PER_ERA;
    let day_of_era = days.wrapping_sub(era.wrapping_mul(DAYS_PER_ERA)) as u64 as i64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / DAYS_PER_YEAR;
    let mut y = year_of_era.wrapping_add(era.wrapping_mul(YEARS_PER_ERA));
    let day_of_year = day_of_era - (DAYS_PER_YEAR * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_portion = (5 * day_of_year + 2) / 153;
    let d = day_of_year - (153 * month_portion + 2) / 5 + 1;
    let m = month_portion + if month_portion < 10 { 3 } else { -9 };
    if m <= 2 {
        y = y.wrapping_add(1);
    }
    (y, m, d)
}

/// `timelib_epoch_days_from_time`.
pub(crate) fn epoch_days_from_time(t: &Time) -> i64 {
    let mut y = t.y;
    if t.m <= 2 {
        y = y.wrapping_sub(1);
    }
    let era = (if y >= 0 { y } else { y.wrapping_sub(399) }) / YEARS_PER_ERA;
    let year_of_era = y.wrapping_sub(era.wrapping_mul(YEARS_PER_ERA));
    let day_of_year = (153 * (t.m + if t.m > 2 { -3 } else { 9 }) + 2) / 5 + t.d - 1;
    let day_of_era = year_of_era * DAYS_PER_YEAR + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era.wrapping_mul(DAYS_PER_ERA)
        .wrapping_add(day_of_era)
        .wrapping_sub(HINNANT_EPOCH_SHIFT)
}

/// `timelib_do_normalize`.
pub(crate) fn do_normalize(t: &mut Time) {
    if t.us != UNSET {
        let (mut us, mut s) = (t.us, t.s);
        range_limit(0, 1_000_000, 1_000_000, &mut us, &mut s);
        t.us = us;
        t.s = s;
    }
    if t.s != UNSET {
        let (mut s, mut i) = (t.s, t.i);
        range_limit(0, 60, 60, &mut s, &mut i);
        t.s = s;
        t.i = i;
        let (mut i, mut h) = (t.i, t.h);
        range_limit(0, 60, 60, &mut i, &mut h);
        t.i = i;
        t.h = h;
        let (mut h, mut d) = (t.h, t.d);
        range_limit(0, 24, 24, &mut h, &mut d);
        t.h = h;
        t.d = d;
    }
    {
        let (mut m, mut y) = (t.m, t.y);
        range_limit(1, 13, 12, &mut m, &mut y);
        t.m = m;
        t.y = y;
    }
    // Short cut if we're doing things against the Epoch
    if t.y == 1970 && t.m == 1 {
        let (y, m, d) = date_from_epoch_days(t.d - 1);
        t.y = y;
        t.m = m;
        t.d = d;
        return;
    }
    let (mut y, mut m, mut d) = (t.y, t.m, t.d);
    while range_limit_days(&mut y, &mut m, &mut d) {}
    range_limit(1, 13, 12, &mut m, &mut y);
    t.y = y;
    t.m = m;
    t.d = d;
}

/// `do_adjust_for_weekday`.
fn adjust_for_weekday(t: &mut Time) {
    let current_dow = day_of_week(t.y, t.m, t.d);
    if t.relative.weekday_behavior == 2 {
        // To make "this week" work, where the current DOW is a "sunday"
        if current_dow == 0 && t.relative.weekday != 0 {
            t.relative.weekday -= 7;
        }
        // To make "sunday this week" work, where the current DOW is not a "sunday"
        if t.relative.weekday == 0 && current_dow != 0 {
            t.relative.weekday = 7;
        }
        t.d = t.d.wrapping_sub(current_dow);
        t.d = t.d.wrapping_add(t.relative.weekday);
        return;
    }
    let mut difference = t.relative.weekday - current_dow;
    if (t.relative.d < 0 && difference < 0)
        || (t.relative.d >= 0 && difference <= -t.relative.weekday_behavior)
    {
        difference += 7;
    }
    if t.relative.weekday >= 0 {
        t.d = t.d.wrapping_add(difference);
    } else {
        t.d = t
            .d
            .wrapping_sub(7 - (t.relative.weekday.abs() - current_dow));
    }
    t.relative.have_weekday_relative = false;
}

/// `do_adjust_relative`.
fn adjust_relative(t: &mut Time) {
    if t.relative.have_weekday_relative {
        adjust_for_weekday(t);
    }
    do_normalize(t);
    if t.have_relative {
        t.us = t.us.wrapping_add(t.relative.us);
        t.s = t.s.wrapping_add(t.relative.s);
        t.i = t.i.wrapping_add(t.relative.i);
        t.h = t.h.wrapping_add(t.relative.h);
        t.d = t.d.wrapping_add(t.relative.d);
        t.m = t.m.wrapping_add(t.relative.m);
        t.y = t.y.wrapping_add(t.relative.y);
    }
    match t.relative.first_last_day_of {
        FIRST_DAY_OF_MONTH => t.d = 1,
        LAST_DAY_OF_MONTH => {
            t.d = 0;
            t.m += 1;
        }
        _ => {}
    }
    do_normalize(t);
}

/// `do_adjust_special_weekday`: "N weekdays".
fn adjust_special_weekday(t: &mut Time) {
    let count = t.relative.special_amount;
    let dow = day_of_week(t.y, t.m, t.d);
    // Add increments of 5 weekdays as a week, leaving the DOW unchanged.
    t.d = t.d.wrapping_add((count / 5).wrapping_mul(7));
    // Deal with the remainder.
    let rem = count % 5;
    if count > 0 {
        if rem == 0 {
            // Head back to Friday if we stop on the weekend.
            if dow == 0 {
                t.d -= 2;
            } else if dow == 6 {
                t.d -= 1;
            }
        } else if dow == 6 {
            // We ended up on Saturday, but there's still work to do, so move to Sunday.
            t.d += 1;
        } else if dow + rem > 5 {
            // We're on a weekday, but we're going past Friday, so skip the weekend.
            t.d += 2;
        }
    } else if rem == 0 {
        if dow == 6 {
            t.d += 2;
        } else if dow == 0 {
            t.d += 1;
        }
    } else if dow == 0 {
        t.d -= 1;
    } else if dow + rem < 1 {
        t.d -= 2;
    }
    t.d = t.d.wrapping_add(rem);
}

/// `do_adjust_special`.
fn adjust_special(t: &mut Time) {
    if t.relative.have_special_relative && t.relative.special_type == SPECIAL_WEEKDAY {
        adjust_special_weekday(t);
    }
    do_normalize(t);
    t.relative.special_type = 0;
    t.relative.special_amount = 0;
}

/// `do_adjust_special_early`.
fn adjust_special_early(t: &mut Time) {
    if t.relative.have_special_relative {
        match t.relative.special_type {
            SPECIAL_DAY_OF_WEEK_IN_MONTH => {
                t.d = 1;
                t.m = t.m.wrapping_add(t.relative.m);
                t.relative.m = 0;
            }
            SPECIAL_LAST_DAY_OF_WEEK_IN_MONTH => {
                t.d = 1;
                t.m = t.m.wrapping_add(t.relative.m).wrapping_add(1);
                t.relative.m = 0;
            }
            _ => {}
        }
    }
    match t.relative.first_last_day_of {
        FIRST_DAY_OF_MONTH => t.d = 1,
        LAST_DAY_OF_MONTH => {
            t.d = 0;
            t.m += 1;
        }
        _ => {}
    }
    do_normalize(t);
}

/// `do_adjust_timezone`: converts the local `sse` (local fields read as UTC) into the real one.
fn adjust_timezone(t: &mut Time, tzi: &Option<ZoneRef>) {
    let zone_ref: Option<ZoneRef> = match t.zone_type {
        ZONE_OFFSET => {
            t.is_localtime = true;
            t.sse = t.sse.wrapping_sub(t.z);
            return;
        }
        ZONE_ABBR => {
            t.is_localtime = true;
            t.sse = t
                .sse
                .wrapping_add(-t.z)
                .wrapping_sub(t.dst.wrapping_mul(3600));
            return;
        }
        ZONE_ID => t.tz_info.clone(),
        _ => tzi.clone(),
    };
    let Some(zone_ref) = zone_ref else {
        return;
    };
    let zone = Zone::load(&zone_ref);
    let cur = zone.info(t.sse);
    let current_offset = cur.offset;
    let probe = t.sse.wrapping_sub(current_offset);
    let after = zone.info(probe);
    let after_offset = after.offset;
    let mut actual_offset = after_offset;
    let mut actual_transition_time: Option<i64> = None; // None: derive from `probe` lazily
    let mut actual_probe = probe;
    if current_offset == after_offset && t.have_zone != 0 {
        // Make sure we're not missing a DST change because we don't know the actual offset yet
        if current_offset >= 0 && t.dst != 0 && !cur.is_dst {
            // Zone or its DST at or east of UTC: the local time read as UTC leaves DST before
            // the actual local time.
            let earlier_ts = t.sse.wrapping_sub(current_offset).wrapping_sub(7200);
            let earlier = zone.info(earlier_ts);
            if earlier.offset != after_offset
                && t.sse.wrapping_sub(earlier.offset) < zone.transition(probe)
            {
                actual_offset = earlier.offset;
                actual_probe = earlier_ts;
            }
        } else if current_offset <= 0 && cur.is_dst && t.dst == 0 {
            // Zone west of UTC: the local time read as UTC leaves DST after the actual local time.
            let later_ts = t.sse.wrapping_sub(current_offset).wrapping_add(7200);
            let later = zone.info(later_ts);
            if later.offset != after_offset
                && t.sse.wrapping_sub(later.offset) >= zone.transition(later_ts)
            {
                actual_offset = later.offset;
                actual_probe = later_ts;
            }
        }
    }
    t.is_localtime = true;
    let adjustment = if current_offset != actual_offset {
        let tt = *actual_transition_time.get_or_insert_with(|| zone.transition(actual_probe));
        let in_transition = tt != i64::MIN
            && t.sse.wrapping_sub(actual_offset) >= tt.wrapping_add(current_offset - actual_offset)
            && t.sse.wrapping_sub(actual_offset) < tt;
        if !in_transition {
            -actual_offset
        } else {
            -current_offset
        }
    } else {
        -current_offset
    };
    t.sse = t.sse.wrapping_add(adjustment);
}

/// `timelib_hms_to_seconds`.
fn hms_to_seconds(h: i64, m: i64, s: i64) -> i64 {
    h.wrapping_mul(3600).wrapping_add(m.wrapping_mul(60)).wrapping_add(s)
}

/// `timelib_update_ts`: resolves the (filled) broken-down time and relatives into `sse`.
pub(crate) fn update_ts(t: &mut Time, tzi: &Option<ZoneRef>) {
    adjust_special_early(t);
    adjust_relative(t);
    adjust_special(t);
    t.sse = hms_to_seconds(t.h, t.i, t.s);
    let days = epoch_days_from_time(t);
    t.sse = t
        .sse
        .wrapping_add(days.wrapping_mul(SECS_PER_DAY / 2))
        .wrapping_add(days.wrapping_mul(SECS_PER_DAY / 2));
    adjust_timezone(t, tzi);
    t.have_relative = false;
    t.relative.have_weekday_relative = false;
    t.relative.have_special_relative = false;
    t.relative.first_last_day_of = 0;
}

/// `timelib_unixtime2local` for the identifier/default zone `zone`.
pub(crate) fn unixtime2local(ts: i64, zone: &ZoneRef) -> Time {
    let info = Zone::load(zone).info(ts);
    let local = ts.wrapping_add(info.offset);
    let days = local.div_euclid(SECS_PER_DAY);
    let rem = local.rem_euclid(SECS_PER_DAY);
    let (y, m, d) = date_from_epoch_days(days);
    let mut t = Time::unset();
    t.y = y;
    t.m = m;
    t.d = d;
    t.h = rem / 3600;
    t.i = (rem % 3600) / 60;
    t.s = rem % 60;
    t.us = 0;
    t.z = info.offset;
    t.dst = info.is_dst as i64;
    t.sse = ts;
    t.tz_info = Some(zone.clone());
    t.zone_type = ZONE_ID;
    t.is_localtime = true;
    t.have_zone = 1;
    t
}

/// `timelib_fill_holes(parsed, now, TIMELIB_NO_CLONE)`.
pub(crate) fn fill_holes(parsed: &mut Time, now: &Time) {
    if parsed.have_date && parsed.have_time == 0 {
        parsed.h = 0;
        parsed.i = 0;
        parsed.s = 0;
        parsed.us = 0;
    }
    if parsed.y != UNSET
        || parsed.m != UNSET
        || parsed.d != UNSET
        || parsed.h != UNSET
        || parsed.i != UNSET
        || parsed.s != UNSET
    {
        if parsed.us == UNSET {
            parsed.us = 0;
        }
    } else if parsed.us == UNSET {
        parsed.us = if now.us != UNSET { now.us } else { 0 };
    }
    let pick = |p: &mut i64, n: i64| {
        if *p == UNSET {
            *p = if n != UNSET { n } else { 0 };
        }
    };
    pick(&mut parsed.y, now.y);
    pick(&mut parsed.m, now.m);
    pick(&mut parsed.d, now.d);
    pick(&mut parsed.h, now.h);
    pick(&mut parsed.i, now.i);
    pick(&mut parsed.s, now.s);
    if parsed.tz_info.is_none() {
        parsed.tz_info = now.tz_info.clone();
        pick(&mut parsed.z, now.z);
        pick(&mut parsed.dst, now.dst);
        if parsed.tz_abbr.is_none() {
            parsed.tz_abbr = now.tz_abbr.clone();
        }
    }
    if parsed.zone_type == ZONE_NONE && now.zone_type != ZONE_NONE {
        parsed.zone_type = now.zone_type;
        parsed.is_localtime = true;
    }
}
