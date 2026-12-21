//! Purpose:
//! The pattern definitions and the ordered rule table of timelib's `parse_date.re` scanner,
//! transcribed one-to-one with the combinators of `super::re`.
//!
//! Called from:
//! - `super::scan::scan` walks `rules()` for every token.
//!
//! Key details:
//! - Rule order is significant: on equal match length the earlier rule wins (re2c semantics).
//! - Named definitions keep the names of `parse_date.re` so the two files can be diffed by eye.

use super::re::{cls, first_bytes, ilit, lit, opt, plus, rep, star, Re};
use std::sync::OnceLock;

/// Identifies the action run when a rule wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rule {
    Yesterday,
    Now,
    Noon,
    MidnightToday,
    Tomorrow,
    Timestamp,
    TimestampMs,
    FirstLastDayOf,
    BackFrontOf,
    WeekdayOf,
    Time12,
    MsSqlTime,
    Time24,
    GnuNoColon,
    Iso8601NoColon,
    American,
    Iso8601Date4,
    Iso8601Date2,
    Iso8601DateX,
    GnuDateShorter,
    GnuDateShort,
    DateFull,
    PointedDate4,
    PointedDate2,
    DateNoDay,
    DateNoDayRev,
    DateTextual,
    DateNoYearRev,
    DateNoColon,
    XmlRpcSoap,
    PgYearDay,
    IsoWeekDay,
    IsoWeek,
    PgTextShort,
    PgTextReverse,
    Clf,
    Year4,
    Ago,
    DayText,
    RelativeTextWeek,
    RelativeText,
    MonthText,
    TzCorrection,
    ShortDateWithTime12,
    ShortDateWithTime,
    Relative,
    Punct,
    Space,
    NulNl,
    Any,
}

/// One compiled rule: its pattern, the first-byte prefilter and the action id.
pub(super) struct Entry {
    pub(super) re: Re,
    pub(super) first: [bool; 256],
    pub(super) rule: Rule,
}

/// The ordered rule table, built once.
pub(super) fn rules() -> &'static [Entry] {
    static T: OnceLock<Vec<Entry>> = OnceLock::new();
    T.get_or_init(build)
}

/// Joins alternatives of case-insensitive literals.
fn ialts(words: &[&str]) -> Re {
    Re::Alt(words.iter().map(|w| ilit(w)).collect())
}

/// Builds the rule table from the named definitions.
fn build() -> Vec<Entry> {
    let nbsp = Re::Lit(vec![0xc2, 0xa0]);
    let nnbsp = Re::Lit(vec![0xe2, 0x80, 0xaf]);
    let space = alt![plus(cls(" \t")), plus(nbsp), plus(nnbsp)];
    let frac = seq![lit("."), plus(cls("0-9"))];
    let ago = ilit("ago");

    let hour24 = alt![seq![opt(cls("01")), cls("0-9")], seq![lit("2"), cls("0-4")]];
    let hour24lz = alt![seq![cls("01"), cls("0-9")], seq![lit("2"), cls("0-4")]];
    let hour12 = alt![seq![opt(lit("0")), cls("1-9")], seq![lit("1"), cls("0-2")]];
    let minute = seq![opt(cls("0-5")), cls("0-9")];
    let minutelz = seq![cls("0-5"), cls("0-9")];
    let second = alt![minute.clone(), lit("60")];
    let secondlz = alt![minutelz.clone(), lit("60")];
    let meridian = seq![
        cls("AaPp"),
        opt(lit(".")),
        cls("Mm"),
        opt(lit(".")),
        cls("\0\t ")
    ];
    let tz = alt![
        seq![
            opt(lit("(")),
            rep(cls("A-Za-z"), 1, 6),
            opt(lit(")"))
        ],
        seq![
            cls("A-Z"),
            plus(cls("a-z")),
            plus(seq![cls("_/-"), plus(cls("A-Za-z"))])
        ]
    ];
    let tzcorrection = seq![
        opt(lit("GMT")),
        cls("+-"),
        alt![
            seq![hour24.clone(), opt(seq![opt(lit(":")), minute.clone()])],
            seq![hour24lz.clone(), minutelz.clone(), secondlz.clone()],
            seq![
                hour24lz.clone(),
                lit(":"),
                minutelz.clone(),
                lit(":"),
                secondlz.clone()
            ]
        ]
    ];
    let daysuf = alt![lit("st"), lit("nd"), lit("rd"), lit("th")];
    let month = alt![seq![opt(lit("0")), cls("0-9")], seq![lit("1"), cls("0-2")]];
    let day = seq![
        alt![seq![opt(cls("0-2")), cls("0-9")], seq![lit("3"), cls("01")]],
        opt(daysuf)
    ];
    let year = rep(cls("0-9"), 1, 4);
    let year2 = rep(cls("0-9"), 2, 2);
    let year4 = rep(cls("0-9"), 4, 4);
    let year4withsign = seq![opt(cls("+-")), year4.clone()];
    let yearx = seq![cls("+-"), rep(cls("0-9"), 5, 19)];
    let dayofyear = alt![
        seq![lit("00"), cls("1-9")],
        seq![lit("0"), cls("1-9"), cls("0-9")],
        seq![cls("1-2"), cls("0-9"), cls("0-9")],
        seq![lit("3"), cls("0-5"), cls("0-9")],
        seq![lit("36"), cls("0-6")]
    ];
    let weekofyear = alt![
        seq![lit("0"), cls("1-9")],
        seq![cls("1-4"), cls("0-9")],
        seq![lit("5"), cls("0-3")]
    ];
    let monthlz = alt![seq![lit("0"), cls("0-9")], seq![lit("1"), cls("0-2")]];
    let daylz = alt![
        seq![lit("0"), cls("0-9")],
        seq![cls("1-2"), cls("0-9")],
        seq![lit("3"), cls("01")]
    ];

    let dayfulls = ialts(&[
        "sundays", "mondays", "tuesdays", "wednesdays", "thursdays", "fridays", "saturdays",
    ]);
    let dayfull = ialts(&[
        "sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday",
    ]);
    let dayabbr = ialts(&["sun", "mon", "tue", "wed", "thu", "fri", "sat", "sun"]);
    let dayspecial = ialts(&["weekday", "weekdays"]);
    let daytext = alt![
        dayfulls.clone(),
        dayfull.clone(),
        dayabbr.clone(),
        dayspecial
    ];
    let monthfull = ialts(&[
        "january", "february", "march", "april", "may", "june", "july", "august", "september",
        "october", "november", "december",
    ]);
    let monthabbr = ialts(&[
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "sept", "oct", "nov", "dec",
    ]);
    let monthroman = Re::Alt(
        [
            "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII",
        ]
        .iter()
        .map(|w| lit(w))
        .collect(),
    );
    let monthtext = alt![monthfull.clone(), monthabbr.clone(), monthroman];

    // Time formats
    let timetiny12 = seq![hour12.clone(), opt(space.clone()), meridian.clone()];
    let timeshort12 = seq![
        hour12.clone(),
        cls(":."),
        minutelz.clone(),
        opt(space.clone()),
        meridian.clone()
    ];
    let timelong12 = seq![
        hour12.clone(),
        cls(":."),
        minute.clone(),
        cls(":."),
        secondlz.clone(),
        opt(space.clone()),
        meridian.clone()
    ];
    let timetiny24 = seq![ilit("t"), hour24.clone()];
    let timeshort24 = seq![opt(ilit("t")), hour24.clone(), cls(":."), minute.clone()];
    let timelong24 = seq![
        opt(ilit("t")),
        hour24.clone(),
        cls(":."),
        minute.clone(),
        cls(":."),
        second.clone()
    ];
    let iso8601long = seq![
        opt(ilit("t")),
        hour24.clone(),
        cls(":."),
        minute.clone(),
        cls(":."),
        second.clone(),
        frac.clone()
    ];
    let iso8601normtz = seq![
        opt(ilit("t")),
        hour24.clone(),
        cls(":."),
        minute.clone(),
        cls(":."),
        secondlz.clone(),
        opt(space.clone()),
        alt![tzcorrection.clone(), tz.clone()]
    ];
    let gnunocolon = seq![opt(ilit("t")), hour24lz.clone(), minutelz.clone()];
    let iso8601nocolon = seq![
        opt(ilit("t")),
        hour24lz.clone(),
        minutelz.clone(),
        secondlz.clone()
    ];

    // Date formats
    let americanshort = seq![month.clone(), lit("/"), day.clone()];
    let american = seq![month.clone(), lit("/"), day.clone(), lit("/"), year.clone()];
    let iso8601dateslash = seq![
        year4.clone(),
        lit("/"),
        monthlz.clone(),
        lit("/"),
        daylz.clone(),
        opt(lit("/"))
    ];
    let dateslash = seq![year4.clone(), lit("/"), month.clone(), lit("/"), day.clone()];
    let iso8601date4 = seq![
        year4withsign,
        lit("-"),
        monthlz.clone(),
        lit("-"),
        daylz.clone()
    ];
    let iso8601date2 = seq![year2.clone(), lit("-"), monthlz.clone(), lit("-"), daylz.clone()];
    let iso8601datex = seq![yearx, lit("-"), monthlz.clone(), lit("-"), daylz.clone()];
    let gnudateshorter = seq![year4.clone(), lit("-"), month.clone()];
    let gnudateshort = seq![year.clone(), lit("-"), month.clone(), lit("-"), day.clone()];
    let pointeddate4 = seq![
        day.clone(),
        cls(".\t-"),
        month.clone(),
        cls(".-"),
        year4.clone()
    ];
    let pointeddate2 = seq![day.clone(), cls(".\t"), month.clone(), lit("."), year2.clone()];
    let sepspace = || star(cls(" \t.-"));
    let datefull = seq![
        day.clone(),
        sepspace(),
        monthtext.clone(),
        sepspace(),
        year.clone()
    ];
    let sep2 = || star(cls(" .\t-"));
    let datenoday = seq![monthtext.clone(), sep2(), year4.clone()];
    let datenodayrev = seq![year4.clone(), sep2(), monthtext.clone()];
    let datetextual = seq![
        monthtext.clone(),
        sep2(),
        day.clone(),
        plus(cls(",.stndrh\t ")),
        year.clone()
    ];
    let datenoyear = seq![
        monthtext.clone(),
        sep2(),
        day.clone(),
        alt![plus(cls(",.stndrh\t ")), cls("\0")]
    ];
    let datenoyearrev = seq![day.clone(), sep2(), monthtext.clone()];
    let datenocolon = seq![year4.clone(), monthlz.clone(), daylz.clone()];

    // Special formats
    let soap = seq![
        year4.clone(),
        lit("-"),
        monthlz.clone(),
        lit("-"),
        daylz.clone(),
        lit("T"),
        hour24lz.clone(),
        lit(":"),
        minutelz.clone(),
        lit(":"),
        secondlz.clone(),
        frac.clone(),
        opt(tzcorrection.clone())
    ];
    let xmlrpc = seq![
        year4.clone(),
        monthlz.clone(),
        daylz.clone(),
        lit("T"),
        hour24.clone(),
        lit(":"),
        minutelz.clone(),
        lit(":"),
        secondlz.clone()
    ];
    let xmlrpcnocolon = seq![
        year4.clone(),
        monthlz.clone(),
        daylz.clone(),
        ilit("t"),
        hour24.clone(),
        minutelz.clone(),
        secondlz.clone()
    ];
    let wddx = seq![
        year4.clone(),
        lit("-"),
        month.clone(),
        lit("-"),
        day.clone(),
        lit("T"),
        hour24.clone(),
        lit(":"),
        minute.clone(),
        lit(":"),
        second.clone()
    ];
    let pgydotd = seq![year4.clone(), opt(cls(".-")), dayofyear];
    let pgtextshort = seq![monthabbr.clone(), lit("-"), daylz.clone(), lit("-"), year.clone()];
    let pgtextreverse = seq![year.clone(), lit("-"), monthabbr.clone(), lit("-"), daylz.clone()];
    let mssqltime = seq![
        hour12.clone(),
        lit(":"),
        minutelz.clone(),
        lit(":"),
        secondlz.clone(),
        cls(":."),
        plus(cls("0-9")),
        meridian.clone()
    ];
    let isoweekday = seq![
        year4.clone(),
        opt(lit("-")),
        lit("W"),
        weekofyear.clone(),
        opt(lit("-")),
        cls("0-7")
    ];
    let isoweek = seq![year4.clone(), opt(lit("-")), lit("W"), weekofyear.clone()];
    let exif = seq![
        year4.clone(),
        lit(":"),
        monthlz.clone(),
        lit(":"),
        daylz.clone(),
        lit(" "),
        hour24lz.clone(),
        lit(":"),
        minutelz.clone(),
        lit(":"),
        secondlz.clone()
    ];
    let firstdayof = ilit("first day of");
    let lastdayof = ilit("last day of");
    let backof = seq![
        ilit("back of "),
        hour24.clone(),
        opt(seq![opt(space.clone()), meridian.clone()])
    ];
    let frontof = seq![
        ilit("front of "),
        hour24.clone(),
        opt(seq![opt(space.clone()), meridian.clone()])
    ];
    let clf = seq![
        day.clone(),
        lit("/"),
        monthabbr.clone(),
        lit("/"),
        year4.clone(),
        lit(":"),
        hour24lz.clone(),
        lit(":"),
        minutelz.clone(),
        lit(":"),
        secondlz.clone(),
        space.clone(),
        tzcorrection.clone()
    ];
    let timestamp = seq![lit("@"), opt(lit("-")), plus(cls("0-9"))];
    let timestampms = seq![
        lit("@"),
        opt(lit("-")),
        plus(cls("0-9")),
        lit("."),
        rep(cls("0-9"), 0, 6)
    ];

    let dateshortwithtimeshort12 = seq![datenoyear.clone(), timeshort12.clone()];
    let dateshortwithtimelong12 = seq![datenoyear.clone(), timelong12.clone()];
    let dateshortwithtimeshort = seq![datenoyear.clone(), timeshort24.clone()];
    let dateshortwithtimelong = seq![datenoyear.clone(), timelong24.clone()];
    let dateshortwithtimelongtz = seq![datenoyear.clone(), iso8601normtz];

    // Relative regexps
    let reltextnumber = ialts(&[
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eight", "eighth",
        "ninth", "tenth", "eleventh", "twelfth",
    ]);
    let reltexttext = ialts(&["next", "last", "previous", "this"]);
    let reltextunit = alt![
        ilit("ms"),
        ilit("\u{b5}s"),
        seq![
            ialts(&[
                "msec",
                "millisecond",
                "\u{b5}sec",
                "microsecond",
                "usec",
                "sec",
                "second",
                "min",
                "minute",
                "hour",
                "day",
                "fortnight",
                "forthnight",
                "month",
                "year"
            ]),
            opt(ilit("s"))
        ],
        ilit("weeks"),
        daytext.clone()
    ];
    let relnumber = seq![star(cls("+-")), star(cls(" \t")), rep(cls("0-9"), 1, 13)];
    let relative = seq![
        relnumber,
        opt(space.clone()),
        alt![reltextunit.clone(), ilit("week")]
    ];
    let relativetext = seq![
        alt![reltextnumber.clone(), reltexttext.clone()],
        space.clone(),
        reltextunit
    ];
    let relativetextweek = seq![reltexttext.clone(), space.clone(), ilit("week")];
    let weekdayof = seq![
        alt![reltextnumber, reltexttext],
        space.clone(),
        alt![dayfulls, dayfull, dayabbr],
        space.clone(),
        ilit("of")
    ];

    let list: Vec<(Rule, Re)> = vec![
        (Rule::Yesterday, ilit("yesterday")),
        (Rule::Now, ilit("now")),
        (Rule::Noon, ilit("noon")),
        (Rule::MidnightToday, alt![ilit("midnight"), ilit("today")]),
        (Rule::Tomorrow, ilit("tomorrow")),
        (Rule::Timestamp, timestamp),
        (Rule::TimestampMs, timestampms),
        (Rule::FirstLastDayOf, alt![firstdayof, lastdayof]),
        (Rule::BackFrontOf, alt![backof, frontof]),
        (Rule::WeekdayOf, weekdayof),
        (Rule::Time12, alt![timetiny12, timeshort12, timelong12]),
        (Rule::MsSqlTime, mssqltime),
        (
            Rule::Time24,
            alt![timetiny24, timeshort24, timelong24, iso8601long]
        ),
        (Rule::GnuNoColon, gnunocolon),
        (Rule::Iso8601NoColon, iso8601nocolon),
        (Rule::American, alt![americanshort, american]),
        (
            Rule::Iso8601Date4,
            alt![iso8601date4, iso8601dateslash, dateslash]
        ),
        (Rule::Iso8601Date2, iso8601date2),
        (Rule::Iso8601DateX, iso8601datex),
        (Rule::GnuDateShorter, gnudateshorter),
        (Rule::GnuDateShort, gnudateshort),
        (Rule::DateFull, datefull),
        (Rule::PointedDate4, pointeddate4),
        (Rule::PointedDate2, pointeddate2),
        (Rule::DateNoDay, datenoday),
        (Rule::DateNoDayRev, datenodayrev),
        (Rule::DateTextual, alt![datetextual, datenoyear]),
        (Rule::DateNoYearRev, datenoyearrev),
        (Rule::DateNoColon, datenocolon),
        (
            Rule::XmlRpcSoap,
            alt![xmlrpc, xmlrpcnocolon, soap, wddx, exif]
        ),
        (Rule::PgYearDay, pgydotd),
        (Rule::IsoWeekDay, isoweekday),
        (Rule::IsoWeek, isoweek),
        (Rule::PgTextShort, pgtextshort),
        (Rule::PgTextReverse, pgtextreverse),
        (Rule::Clf, clf),
        (Rule::Year4, year4),
        (Rule::Ago, ago),
        (Rule::DayText, daytext),
        (Rule::RelativeTextWeek, relativetextweek),
        (Rule::RelativeText, relativetext),
        (Rule::MonthText, alt![monthfull, monthabbr]),
        (Rule::TzCorrection, alt![tzcorrection, tz]),
        (
            Rule::ShortDateWithTime12,
            alt![dateshortwithtimeshort12, dateshortwithtimelong12]
        ),
        (
            Rule::ShortDateWithTime,
            alt![
                dateshortwithtimeshort,
                dateshortwithtimelong,
                dateshortwithtimelongtz
            ]
        ),
        (Rule::Relative, relative),
        (Rule::Punct, cls(".,")),
        (Rule::Space, space),
        (Rule::NulNl, cls("\0\n")),
        (Rule::Any, Re::Set(Box::new([true; 256]))),
    ];
    list.into_iter()
        .map(|(rule, re)| {
            let mut first = [false; 256];
            let empty = first_bytes(&re, &mut first);
            if empty {
                first = [true; 256];
            }
            Entry { re, first, rule }
        })
        .collect()
}
