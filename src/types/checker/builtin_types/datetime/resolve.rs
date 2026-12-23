//! Purpose:
//! The `DateTime` side of the date grammar: construction, `modify()` and `getLastErrors()`,
//! all answered by the elephc-tz port of timelib through `__elephc_date_resolve`.
//!
//! Called from:
//! - DateTime and DateTimeImmutable declaration injection (`injection`, `setters`, `factories`,
//!   `basics`).
//!
//! Key details:
//! - The request and answer records are documented in `elephc_tz::timelib::object`.
//! - `DateTime::$lastErrors` is shared by both classes, as php keeps one error list; `""` means the
//!   last parse had neither warnings nor errors (`getLastErrors()` answers `false`).

use crate::parser::ast::{BinOp, CastType, ClassMethod, Expr, Stmt, TypeExpr};
use crate::synthetic_class::{
    e_array_assoc, e_binop, e_bool, e_call, e_cast, e_clone, e_concat_all, e_float, e_index, e_int,
    e_new, e_null, e_static_call, e_static_prop, e_str, e_ternary, e_this, e_this_prop, e_var, s_array_assign, s_assign, s_expr, s_if,
    s_prop_assign, s_return, s_static_prop_assign, s_throw, s_while,
};

use super::ast::method;
use super::bodies::zone_is_fixed;

/// Field separator of the bridge records.
const FIELD: &str = "\u{1}";
/// Separator inside a diagnostics field.
const PAIR: &str = "\u{2}";

/// Writes `name::$lastErrors = value`.
pub(super) fn set_last_errors(value: Expr) -> Stmt {
    s_static_prop_assign("DateTime", "lastErrors", value)
}

/// The `getLastErrors()` record `createFromFormat()` leaves when the string does not match.
pub(super) fn format_failure_record() -> Expr {
    e_str("\u{1}0\u{2}The date string failed to match the format")
}

/// `$r[index]`.
fn field(index: i64) -> Expr {
    e_index(e_var("__r"), e_int(index))
}

/// `$r = DateTime::__elephc_resolve("<mode>\x01" . kind . "\x01" . sec . ...)`.
fn request(mode: &str, kind: Expr, sec: Expr, us: Expr, zone: Expr, input: Expr) -> Stmt {
    s_assign(
        "__r",
        e_static_call(
            "DateTime",
            "__elephc_resolve",
            vec![e_concat_all(vec![
                e_str(&format!("{mode}{FIELD}")),
                kind,
                e_str(FIELD),
                sec,
                e_str(FIELD),
                us,
                e_str(FIELD),
                zone,
                e_str(FIELD),
                input,
            ])],
        ),
    )
}

/// `if ($r[0] !== "1") throw new DateMalformedStringException(prefix . $r[7]);`.
fn throw_on_failure(prefix: &str) -> Stmt {
    let message = if prefix.is_empty() {
        field(7)
    } else {
        e_binop(e_str(prefix), BinOp::Concat, field(7))
    };
    s_if(
        e_binop(field(0), BinOp::StrictNotEq, e_str("1")),
        vec![s_throw(e_new("DateMalformedStringException", vec![message]))],
        vec![],
        None,
    )
}

/// Builds `DateTime::__elephc_resolve(string $request): array`: one bridge call, remembering
/// its diagnostics for `getLastErrors()`.
pub(super) fn datetime_resolve() -> ClassMethod {
    let body = vec![
        s_assign(
            "__r",
            e_call(
                "explode",
                vec![e_str(FIELD), e_call("__elephc_date_resolve", vec![e_var("request")]), e_int(8)],
            ),
        ),
        s_if(
            e_binop(
                e_binop(field(5), BinOp::StrictEq, e_str("")),
                BinOp::And,
                e_binop(field(6), BinOp::StrictEq, e_str("")),
            ),
            vec![set_last_errors(e_str(""))],
            vec![],
            Some(vec![set_last_errors(e_concat_all(vec![field(5), e_str(FIELD), field(6)]))]),
        ),
        s_return(e_var("__r")),
    ];
    let mut built = method(
        "__elephc_resolve",
        vec![("request".to_string(), Some(TypeExpr::Str), None, false)],
        Some(TypeExpr::Array(Box::new(TypeExpr::Str))),
        body,
    );
    built.is_static = true;
    built
}

/// The body of `__construct(string $datetime = "now", ?DateTimeZone $timezone = null)`.
pub(super) fn construct() -> Vec<Stmt> {
    vec![
        s_if(
            e_binop(e_var("timezone"), BinOp::StrictEq, e_null()),
            vec![
                s_assign("__zone", e_call("date_default_timezone_get", vec![])),
                s_assign("__kind", e_str("0")),
            ],
            vec![],
            Some(vec![
                s_assign(
                    "__zone",
                    crate::synthetic_class::e_method_call(e_var("timezone"), "getName", vec![]),
                ),
                s_assign("__kind", e_str("1")),
                s_if(
                    zone_is_fixed(e_var("__zone")),
                    vec![s_assign("__kind", e_str("2"))],
                    vec![],
                    None,
                ),
            ]),
        ),
        request("C", e_var("__kind"), e_str("0"), e_str("0"), e_var("__zone"), e_var("datetime")),
        throw_on_failure(""),
        s_prop_assign(e_this(), "timestamp", e_cast(CastType::Int, field(1))),
        s_prop_assign(e_this(), "microsecond", e_cast(CastType::Int, field(2))),
        s_prop_assign(e_this(), "timezone_name", field(3)),
        s_prop_assign(e_this(), "__elephc_fixed_zone", e_binop(field(4), BinOp::StrictEq, e_str("1"))),
        s_prop_assign(e_this(), "__elephc_initialized", e_bool(true)),
    ]
}

/// The body of `modify(string $modifier)`: `$this` for the mutable class, a clone otherwise.
pub(super) fn modify(mutable: bool) -> Vec<Stmt> {
    let class_label = if mutable { "DateTime" } else { "DateTimeImmutable" };
    let target = || if mutable { e_this() } else { e_var("__new") };
    let mut body = vec![
        s_assign("__kind", e_str("1")),
        s_if(e_this_prop("__elephc_fixed_zone"), vec![s_assign("__kind", e_str("2"))], vec![], None),
        request(
            "M",
            e_var("__kind"),
            e_cast(CastType::String, e_this_prop("timestamp")),
            e_cast(CastType::String, e_this_prop("microsecond")),
            e_this_prop("timezone_name"),
            e_var("modifier"),
        ),
        throw_on_failure(&format!("{class_label}::modify(): ")),
    ];
    if !mutable {
        body.push(s_assign("__new", e_clone(e_this())));
    }
    body.extend([
        s_prop_assign(target(), "timestamp", e_cast(CastType::Int, field(1))),
        s_prop_assign(target(), "microsecond", e_cast(CastType::Int, field(2))),
        // Only an "@<timestamp>" modifier moves the object to another zone (UTC).
        s_if(
            e_binop(
                e_binop(field(3), BinOp::StrictEq, e_str("+00:00")),
                BinOp::And,
                e_binop(e_this_prop("timezone_name"), BinOp::StrictNotEq, e_str("+00:00")),
            ),
            vec![
                s_prop_assign(target(), "timezone_name", e_str("+00:00")),
                s_prop_assign(target(), "__elephc_fixed_zone", e_bool(true)),
            ],
            vec![],
            None,
        ),
        s_return(target()),
    ]);
    body
}

/// The `__elephc_date_resolve` answer for a `date_parse()` (`P`) or `date_parse_from_format()`
/// (`F`) request, turned into php's array.
fn parse_record(mode: &str, split: Expr, input: Expr) -> Vec<Stmt> {
    let request = e_concat_all(vec![
        e_str(&format!("{mode}{FIELD}0{FIELD}0{FIELD}0{FIELD}")),
        split,
        e_str(FIELD),
        input,
    ]);
    let part = |index: i64| e_index(e_var("__parts"), e_int(index));
    let is_empty = |index: i64| e_binop(part(index), BinOp::StrictEq, e_str(""));
    let number = |index: i64| e_cast(CastType::Int, part(index));
    let unset_or_int =
        |index: i64| e_ternary(is_empty(index), e_bool(false), number(index));
    let mut body = vec![s_assign(
        "__parts",
        e_call("explode", vec![e_str(FIELD), e_call("__elephc_date_resolve", vec![request])]),
    )];
    body.extend(decode_pairs(7, "__warnings", "__wc"));
    body.extend(decode_pairs(8, "__errors", "__ec"));
    body.push(s_assign(
        "__out",
        e_array_assoc(vec![
            (e_str("year"), unset_or_int(0)),
            (e_str("month"), unset_or_int(1)),
            (e_str("day"), unset_or_int(2)),
            (e_str("hour"), unset_or_int(3)),
            (e_str("minute"), unset_or_int(4)),
            (e_str("second"), unset_or_int(5)),
            (
                e_str("fraction"),
                e_ternary(
                    is_empty(6),
                    e_bool(false),
                    e_binop(e_cast(CastType::Float, part(6)), BinOp::Div, e_float(1_000_000.0)),
                ),
            ),
            (e_str("warning_count"), e_var("__wc")),
            (e_str("warnings"), e_var("__warnings")),
            (e_str("error_count"), e_var("__ec")),
            (e_str("errors"), e_var("__errors")),
            (e_str("is_localtime"), e_binop(part(9), BinOp::StrictEq, e_str("1"))),
        ]),
    ));
    let put = |key: &str, value: Expr| s_array_assign("__out", e_str(key), value);
    let zone_is = |kind: &str| e_binop(part(10), BinOp::StrictEq, e_str(kind));
    let is_dst = || e_binop(part(12), BinOp::StrictEq, e_str("1"));
    body.push(s_if(
        e_binop(part(9), BinOp::StrictEq, e_str("1")),
        vec![
            put("zone_type", number(10)),
            s_if(
                zone_is("3"),
                vec![
                    s_if(
                        e_binop(part(13), BinOp::StrictNotEq, e_str("")),
                        vec![put("tz_abbr", part(13))],
                        vec![],
                        None,
                    ),
                    s_if(
                        e_binop(part(14), BinOp::StrictNotEq, e_str("")),
                        vec![put("tz_id", part(14))],
                        vec![],
                        None,
                    ),
                ],
                vec![(
                    e_binop(zone_is("1"), BinOp::Or, zone_is("2")),
                    vec![
                        put("zone", unset_or_int(11)),
                        put("is_dst", is_dst()),
                        s_if(zone_is("2"), vec![put("tz_abbr", part(13))], vec![], None),
                    ],
                )],
                None,
            ),
        ],
        vec![],
        None,
    ));
    let relative_put = |key: &str, value: Expr| s_array_assign("__rel", e_str(key), value);
    body.push(s_if(
        e_binop(part(15), BinOp::StrictEq, e_str("1")),
        vec![
            s_assign(
                "__rel",
                e_array_assoc(vec![
                    (e_str("year"), number(16)),
                    (e_str("month"), number(17)),
                    (e_str("day"), number(18)),
                    (e_str("hour"), number(19)),
                    (e_str("minute"), number(20)),
                    (e_str("second"), number(21)),
                ]),
            ),
            s_if(
                e_binop(part(22), BinOp::StrictNotEq, e_str("")),
                vec![relative_put("weekday", number(22))],
                vec![],
                None,
            ),
            s_if(
                e_binop(part(23), BinOp::StrictNotEq, e_str("")),
                vec![relative_put("weekdays", number(23))],
                vec![],
                None,
            ),
            s_if(
                e_binop(part(24), BinOp::StrictEq, e_str("1")),
                vec![relative_put("first_day_of_month", e_bool(true))],
                vec![],
                None,
            ),
            s_if(
                e_binop(part(24), BinOp::StrictEq, e_str("2")),
                vec![relative_put("last_day_of_month", e_bool(true))],
                vec![],
                None,
            ),
            put("relative", e_var("__rel")),
        ],
        vec![],
        None,
    ));
    body.push(s_return(e_var("__out")));
    body
}

/// The body of `__elephc_date_parse(string $datetime): array`.
pub(super) fn date_parse() -> Vec<Stmt> {
    parse_record("P", e_str(""), e_var("datetime"))
}

/// The body of `__elephc_date_parse_from_format(string $format, string $datetime): array`.
pub(super) fn date_parse_from_format() -> Vec<Stmt> {
    parse_record(
        "F",
        e_cast(CastType::String, e_call("strlen", vec![e_var("format")])),
        e_concat_all(vec![e_var("format"), e_var("datetime")]),
    )
}

/// The `'0'`/`'1'` DST flag of `$this`'s fixed zone (`format('I')`).
pub(super) fn fixed_dst_flag() -> Expr {
    let request = e_concat_all(vec![
        e_str(&format!("I{FIELD}2{FIELD}0{FIELD}0{FIELD}")),
        e_this_prop("timezone_name"),
        e_str(FIELD),
    ]);
    e_index(
        e_call("explode", vec![e_str(FIELD), e_call("__elephc_date_resolve", vec![request]), e_int(8)]),
        e_int(1),
    )
}

/// The body of `setTime()` (`mode` `T`) and `setDate()` (`D`): php writes the fields into the
/// object's time and recomputes the instant, keeping the DST side inside a repeated hour.
/// `getLastErrors()` is untouched.
pub(super) fn set_fields(mode: &str, parts: Vec<Expr>, mutable: bool) -> Vec<Stmt> {
    let mut input = Vec::new();
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            input.push(e_str(":"));
        }
        input.push(e_cast(CastType::String, part));
    }
    let request = e_concat_all(vec![
        e_str(&format!("{mode}{FIELD}")),
        e_var("__kind"),
        e_str(FIELD),
        e_cast(CastType::String, e_this_prop("timestamp")),
        e_str(FIELD),
        e_cast(CastType::String, e_this_prop("microsecond")),
        e_str(FIELD),
        e_this_prop("timezone_name"),
        e_str(FIELD),
        e_concat_all(input),
    ]);
    let target = || if mutable { e_this() } else { e_var("__new") };
    let mut body = vec![
        s_assign("__kind", e_str("1")),
        s_if(e_this_prop("__elephc_fixed_zone"), vec![s_assign("__kind", e_str("2"))], vec![], None),
        s_assign(
            "__r",
            e_call("explode", vec![e_str(FIELD), e_call("__elephc_date_resolve", vec![request]), e_int(8)]),
        ),
    ];
    if !mutable {
        body.push(s_assign("__new", e_clone(e_this())));
    }
    body.extend([
        s_prop_assign(target(), "timestamp", e_cast(CastType::Int, field(1))),
        s_prop_assign(target(), "microsecond", e_cast(CastType::Int, field(2))),
        s_return(target()),
    ]);
    body
}

/// Appends the loop turning `position \x02 text` pairs of `$__parts[index]` into `$name`.
fn decode_pairs(index: i64, name: &str, count: &str) -> Vec<Stmt> {
    vec![
        s_assign("__f", e_call("explode", vec![e_str(PAIR), e_index(e_var("__parts"), e_int(index))])),
        s_assign("__n", e_call("count", vec![e_var("__f")])),
        // An int-keyed hash from the start: a bare `[]` would be typed as a list and refuse
        // the sparse position keys.
        s_assign(name, e_array_assoc(vec![(e_int(-1), e_str(""))])),
        s_expr(e_call("unset", vec![e_index(e_var(name), e_int(-1))])),
        s_assign(count, e_call("intdiv", vec![e_var("__n"), e_int(2)])),
        s_assign("__i", e_int(1)),
        s_while(
            e_binop(e_var("__i"), BinOp::Lt, e_var("__n")),
            vec![
                s_array_assign(
                    name,
                    e_cast(
                        CastType::Int,
                        e_index(e_var("__f"), e_binop(e_var("__i"), BinOp::Sub, e_int(1))),
                    ),
                    e_index(e_var("__f"), e_var("__i")),
                ),
                s_assign("__i", e_binop(e_var("__i"), BinOp::Add, e_int(2))),
            ],
        ),
    ]
}

/// The body of the static `getLastErrors(): array|false`.
pub(super) fn get_last_errors() -> Vec<Stmt> {
    let mut body = vec![
        s_assign("__s", e_static_prop("DateTime", "lastErrors")),
        s_if(
            e_binop(e_var("__s"), BinOp::StrictEq, e_str("")),
            vec![s_return(e_bool(false))],
            vec![],
            None,
        ),
        s_assign("__parts", e_call("explode", vec![e_str(FIELD), e_var("__s")])),
    ];
    body.extend(decode_pairs(0, "__warnings", "__wc"));
    body.extend(decode_pairs(1, "__errors", "__ec"));
    body.push(s_return(e_array_assoc(vec![
        (e_str("warning_count"), e_var("__wc")),
        (e_str("warnings"), e_var("__warnings")),
        (e_str("error_count"), e_var("__ec")),
        (e_str("errors"), e_var("__errors")),
    ])));
    body
}
