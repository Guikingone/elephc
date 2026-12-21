//! Purpose:
//! The parsed-date model of the timelib port: the broken-down time, the relative-time record,
//! the error/warning messages and the constants shared by the scanner and the calculator.
//!
//! Called from:
//! - `super::scan` fills it while tokenizing, `super::calc` resolves it into a timestamp.
//!
//! Key details:
//! - Field meanings and the `UNSET` sentinel mirror `timelib_time` / `timelib_rel_time`.
//! - `have_time` is a counter (the `gnunocolon` rule bumps it to 2), `have_zone` likewise.

/// timelib's "field not set" sentinel.
pub(crate) const UNSET: i64 = -9_999_999;

/// Zone kind: none parsed.
pub(crate) const ZONE_NONE: u8 = 0;
/// Zone kind: numeric offset.
pub(crate) const ZONE_OFFSET: u8 = 1;
/// Zone kind: abbreviation.
pub(crate) const ZONE_ABBR: u8 = 2;
/// Zone kind: tz database identifier.
pub(crate) const ZONE_ID: u8 = 3;

/// `special.type` of "N weekdays".
pub(crate) const SPECIAL_WEEKDAY: u32 = 1;
/// `special.type` of "first monday of".
pub(crate) const SPECIAL_DAY_OF_WEEK_IN_MONTH: u32 = 2;
/// `special.type` of "last monday of".
pub(crate) const SPECIAL_LAST_DAY_OF_WEEK_IN_MONTH: u32 = 3;
/// `first_last_day_of` for "first day of".
pub(crate) const FIRST_DAY_OF_MONTH: i64 = 1;
/// `first_last_day_of` for "last day of".
pub(crate) const LAST_DAY_OF_MONTH: i64 = 2;

/// One scanner error or warning with its position in the trimmed input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// Byte offset of the offending token in the (trimmed) input.
    pub position: usize,
    /// The byte at that offset (`0` at the end).
    pub character: u8,
    /// timelib's message text.
    pub message: &'static str,
}

/// timelib's relative-time record.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rel {
    pub y: i64,
    pub m: i64,
    pub d: i64,
    pub h: i64,
    pub i: i64,
    pub s: i64,
    pub us: i64,
    pub weekday: i64,
    pub weekday_behavior: i64,
    pub first_last_day_of: i64,
    pub special_type: u32,
    pub special_amount: i64,
    pub have_weekday_relative: bool,
    pub have_special_relative: bool,
}

/// The zone a parsed or resolved time lives in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ZoneRef {
    /// The process default zone (libc's `TZ`).
    Default,
    /// A tz database identifier (canonical spelling).
    Id(String),
}

/// timelib's broken-down time.
#[derive(Clone, Debug)]
pub(crate) struct Time {
    pub y: i64,
    pub m: i64,
    pub d: i64,
    pub h: i64,
    pub i: i64,
    pub s: i64,
    pub us: i64,
    pub z: i64,
    pub dst: i64,
    pub tz_abbr: Option<String>,
    pub tz_info: Option<ZoneRef>,
    pub zone_type: u8,
    pub is_localtime: bool,
    pub have_time: i64,
    pub have_date: bool,
    pub have_zone: i64,
    pub have_relative: bool,
    pub relative: Rel,
    pub sse: i64,
}

impl Time {
    /// A fresh time with every field unset, as `timelib_strtotime` initializes it.
    pub(crate) fn unset() -> Time {
        Time {
            y: UNSET,
            m: UNSET,
            d: UNSET,
            h: UNSET,
            i: UNSET,
            s: UNSET,
            us: UNSET,
            z: UNSET,
            dst: UNSET,
            tz_abbr: None,
            tz_info: None,
            zone_type: ZONE_NONE,
            is_localtime: false,
            have_time: 0,
            have_date: false,
            have_zone: 0,
            have_relative: false,
            relative: Rel::default(),
            sse: 0,
        }
    }
}
