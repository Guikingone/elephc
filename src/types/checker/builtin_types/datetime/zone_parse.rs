//! Purpose:
//! Synthetic helpers `DateTimeZone` construction uses to resolve one zone token to the name and
//! offset PHP stores on the object, plus the abbreviation and identifier tables behind them.
//!
//! Called from:
//! - `crate::types::checker::builtin_types::datetime::injection` adds the helpers to `DateTime`.
//!
//! Key details:
//! - Abbreviations resolve to PHP's tzdb fixed offsets (the first `listAbbreviations()` row),
//!   embedded at compile time from `elephc_tz::abbreviations()`.
//! - Date/time strings are not split here: the `elephc-tz` grammar reads their zone.

use crate::parser::ast::{BinOp, CastType, TypeExpr};
use crate::synthetic_class::{
    e_array, e_array_assoc, e_binop, e_bool, e_call, e_cast, e_concat, e_index, e_int,
    e_static_call, e_str, e_ternary, e_var, s_assign, s_foreach, s_if, s_return,
};

use super::ast::method;

/// Builds `DateTime::__elephc_parse_zone_token(string $token): array|false`.
///
/// Resolves one whitespace-free token: `Z`, `GMT±...`, `UTC[±...]`, a numeric offset, a
/// tzdb abbreviation, or an IANA identifier. Returns `[name, offset, kind]` or `false`.
pub(super) fn datetime_parse_zone_token() -> crate::parser::ast::ClassMethod {
    let var = e_var;
    let call = |name: &str, args: Vec<crate::parser::ast::Expr>| e_call(name, args);
    let static_call = |method: &str, args: Vec<crate::parser::ast::Expr>| {
        e_static_call("DateTime", method, args)
    };
    let body = vec![
        s_assign("len", call("strlen", vec![var("token")])),
        s_if(
            e_binop(var("len"), BinOp::StrictEq, e_int(0)),
            vec![s_return(e_bool(false))],
            vec![],
            None,
        ),
        s_assign(
            "last",
            call("substr", vec![var("token"), e_neg_one(), e_int(1)]),
        ),
        s_if(
            e_binop(
                e_binop(var("last"), BinOp::StrictEq, e_str("Z")),
                BinOp::Or,
                e_binop(var("last"), BinOp::StrictEq, e_str("z")),
            ),
            vec![s_if(
                e_binop(var("len"), BinOp::StrictEq, e_int(1)),
                vec![s_return(e_array(vec![
                    e_str("Z"),
                    e_int(0),
                    e_int(0),
                ]))],
                vec![],
                None,
            )],
            vec![],
            None,
        ),
        s_if(
            e_binop(var("len"), BinOp::GtEq, e_int(3)),
            vec![
                s_assign(
                    "head",
                    call(
                        "strtoupper",
                        vec![call("substr", vec![var("token"), e_int(0), e_int(3)])],
                    ),
                ),
                s_if(
                    e_binop(
                        e_binop(var("head"), BinOp::StrictEq, e_str("GMT")),
                        BinOp::Or,
                        e_binop(var("head"), BinOp::StrictEq, e_str("UTC")),
                    ),
                    vec![
                        s_if(
                            e_binop(var("len"), BinOp::StrictEq, e_int(3)),
                            vec![s_return(e_array(vec![
                                var("head"),
                                e_int(0),
                                e_int(0),
                            ]))],
                            vec![],
                            None,
                        ),
                        s_assign(
                            "rest",
                            call("substr", vec![var("token"), e_int(3)]),
                        ),
                        s_assign(
                            "first",
                            call("substr", vec![var("rest"), e_int(0), e_int(1)]),
                        ),
                        s_if(
                            e_binop(
                                e_binop(var("first"), BinOp::StrictEq, e_str("+")),
                                BinOp::Or,
                                e_binop(var("first"), BinOp::StrictEq, e_str("-")),
                            ),
                            vec![
                                s_assign(
                                    "parts",
                                    static_call("__elephc_zone_offset_parts", vec![var("rest"), var("permissive")]),
                                ),
                                s_if(
                                    e_binop(var("parts"), BinOp::StrictEq, e_bool(false)),
                                    vec![s_return(e_bool(false))],
                                    vec![],
                                    None,
                                ),
                                s_if(
                                    e_binop(var("head"), BinOp::StrictEq, e_str("UTC")),
                                    vec![s_return(e_array(vec![
                                        e_str("UTC"),
                                        e_int(0),
                                        e_int(0),
                                    ]))],
                                    vec![],
                                    None,
                                ),
                                s_return(e_array(vec![
                                    e_index(var("parts"), e_int(1)),
                                    e_index(var("parts"), e_int(0)),
                                    e_int(0),
                                ])),
                            ],
                            vec![],
                            Some(vec![s_return(e_bool(false))]),
                        ),
                    ],
                    vec![],
                    None,
                ),
            ],
            vec![],
            None,
        ),
        s_assign(
            "first",
            call("substr", vec![var("token"), e_int(0), e_int(1)]),
        ),
        s_if(
            e_binop(
                e_binop(var("first"), BinOp::StrictEq, e_str("+")),
                BinOp::Or,
                e_binop(var("first"), BinOp::StrictEq, e_str("-")),
            ),
            vec![
                s_assign(
                    "parts",
                    static_call("__elephc_zone_offset_parts", vec![var("token"), var("permissive")]),
                ),
                s_if(
                    e_binop(var("parts"), BinOp::StrictEq, e_bool(false)),
                    vec![s_return(e_bool(false))],
                    vec![],
                    None,
                ),
                s_return(e_array(vec![
                    e_index(var("parts"), e_int(1)),
                    e_index(var("parts"), e_int(0)),
                    e_int(0),
                ])),
            ],
            vec![],
            None,
        ),
        s_if(
            call("ctype_alpha", vec![var("token")]),
            vec![
                s_assign("key", call("strtoupper", vec![var("token")])),
                s_assign(
                    "table",
                    static_call("__elephc_abbreviation_offsets", vec![]),
                ),
                s_if(
                    call("isset", vec![e_index(var("table"), var("key"))]),
                    vec![s_return(e_array(vec![
                        var("key"),
                        e_index(var("table"), var("key")),
                        e_int(0),
                    ]))],
                    vec![],
                    None,
                ),
            ],
            vec![],
            None,
        ),
        // TZif identifiers without a slash still reach here (`EST5EDT`, `CST6CDT`,
        // `PST8PDT`, `Factory`, ...). Validate every token against the tzdb list, not only
        // the names that happen to contain `/`.
        s_assign("ids", static_call("__elephc_timezone_ids", vec![])),
        s_assign("lower", call("strtolower", vec![var("token")])),
        s_foreach(
            var("ids"),
            None,
            "id",
            vec![s_if(
                e_binop(
                    call("strtolower", vec![var("id")]),
                    BinOp::StrictEq,
                    var("lower"),
                ),
                vec![s_return(e_array(vec![
                    var("token"),
                    e_int(0),
                    e_int(1),
                ]))],
                vec![],
                None,
            )],
        ),
        s_return(e_bool(false)),
    ];
    let mut built = method(
        "__elephc_parse_zone_token",
        vec![
            ("token".to_string(), Some(TypeExpr::Str), None, false),
            ("permissive".to_string(), Some(TypeExpr::Bool), Some(e_bool(false)), false),
        ],
        Some(t_mixed()),
        body,
    );
    built.is_static = true;
    built
}

/// Builds `DateTime::__elephc_zone_offset_parts(string $text): array|false`.
///
/// Parses `±H[:MM]`, `±HH[:MM]`, `±HHMM`, and `±HMM`, returning `[offset_seconds, ±HH:MM]`.
pub(super) fn datetime_zone_offset_parts() -> crate::parser::ast::ClassMethod {
    let var = e_var;
    let call = |name: &str, args: Vec<crate::parser::ast::Expr>| e_call(name, args);
    let len_call = |name: &str| call("strlen", vec![var(name)]);
    let body = vec![
        s_if(
            e_binop(len_call("text"), BinOp::Lt, e_int(2)),
            vec![s_return(e_bool(false))],
            vec![],
            None,
        ),
        s_assign("sign", call("substr", vec![var("text"), e_int(0), e_int(1)])),
        s_if(
            e_binop(
                e_binop(var("sign"), BinOp::StrictNotEq, e_str("+")),
                BinOp::And,
                e_binop(var("sign"), BinOp::StrictNotEq, e_str("-")),
            ),
            vec![s_return(e_bool(false))],
            vec![],
            None,
        ),
        s_assign("body", call("substr", vec![var("text"), e_int(1)])),
        s_assign("blen", len_call("body")),
        s_assign("colon", call("strpos", vec![var("body"), e_str(":")])),
        s_assign("sec", e_str("0")),
        s_if(
            e_binop(var("colon"), BinOp::StrictNotEq, e_bool(false)),
            vec![
                s_assign(
                    "h",
                    call("substr", vec![var("body"), e_int(0), var("colon")]),
                ),
                s_assign(
                    "m",
                    call(
                        "substr",
                        vec![var("body"), e_binop(var("colon"), BinOp::Add, e_int(1))],
                    ),
                ),
                // `±HH:MM:SS`: a second colon splits the seconds off the minutes.
                s_assign("colon2", call("strpos", vec![var("m"), e_str(":")])),
                s_if(
                    e_binop(var("colon2"), BinOp::StrictNotEq, e_bool(false)),
                    vec![
                        s_assign(
                            "sec",
                            call("substr", vec![var("m"), e_binop(var("colon2"), BinOp::Add, e_int(1))]),
                        ),
                        s_assign("m", call("substr", vec![var("m"), e_int(0), var("colon2")])),
                        s_if(
                            e_binop(
                                e_binop(len_call("sec"), BinOp::StrictNotEq, e_int(2)),
                                BinOp::Or,
                                e_binop(
                                    call("ctype_digit", vec![var("sec")]),
                                    BinOp::StrictEq,
                                    e_bool(false),
                                ),
                            ),
                            vec![s_return(e_bool(false))],
                            vec![],
                            None,
                        ),
                    ],
                    vec![],
                    None,
                ),
                s_if(
                    e_binop(
                        e_binop(
                            e_binop(len_call("m"), BinOp::Lt, e_int(1)),
                            BinOp::Or,
                            e_binop(len_call("m"), BinOp::Gt, e_int(2)),
                        ),
                        BinOp::Or,
                        e_binop(
                            call("ctype_digit", vec![var("h")]),
                            BinOp::StrictEq,
                            e_bool(false),
                        ),
                    ),
                    vec![s_return(e_bool(false))],
                    vec![],
                    None,
                ),
                s_if(
                    e_binop(
                        call("ctype_digit", vec![var("m")]),
                        BinOp::StrictEq,
                        e_bool(false),
                    ),
                    vec![s_return(e_bool(false))],
                    vec![],
                    None,
                ),
            ],
            vec![],
            Some(vec![
                s_if(
                    e_binop(
                        call("ctype_digit", vec![var("body")]),
                        BinOp::StrictEq,
                        e_bool(false),
                    ),
                    vec![s_return(e_bool(false))],
                    vec![],
                    None,
                ),
                s_if(
                    e_binop(
                        e_binop(var("blen"), BinOp::StrictEq, e_int(1)),
                        BinOp::Or,
                        e_binop(var("blen"), BinOp::StrictEq, e_int(2)),
                    ),
                    vec![
                        s_assign("h", var("body")),
                        s_assign("m", e_str("0")),
                    ],
                    vec![],
                    Some(vec![
                        s_if(
                            e_binop(var("blen"), BinOp::StrictEq, e_int(3)),
                            vec![
                                s_assign(
                                    "h",
                                    call("substr", vec![var("body"), e_int(0), e_int(1)]),
                                ),
                                s_assign(
                                    "m",
                                    call("substr", vec![var("body"), e_int(1), e_int(2)]),
                                ),
                            ],
                            vec![],
                            Some(vec![
                                s_if(
                                    e_binop(var("blen"), BinOp::StrictEq, e_int(4)),
                                    vec![
                                        s_assign(
                                            "h",
                                            call(
                                                "substr",
                                                vec![var("body"), e_int(0), e_int(2)],
                                            ),
                                        ),
                                        s_assign(
                                            "m",
                                            call(
                                                "substr",
                                                vec![var("body"), e_int(2), e_int(2)],
                                            ),
                                        ),
                                    ],
                                    vec![],
                                    Some(vec![
                                        // `±HMMSS` and `±HHMMSS`.
                                        s_if(
                                            e_binop(var("blen"), BinOp::StrictEq, e_int(6)),
                                            vec![
                                                s_assign("hl", e_int(2)),
                                                s_assign(
                                                    "h",
                                                    call("substr", vec![var("body"), e_int(0), var("hl")]),
                                                ),
                                                s_assign(
                                                    "m",
                                                    call("substr", vec![var("body"), var("hl"), e_int(2)]),
                                                ),
                                                s_assign(
                                                    "sec",
                                                    call(
                                                        "substr",
                                                        vec![var("body"), e_binop(var("hl"), BinOp::Add, e_int(2)), e_int(2)],
                                                    ),
                                                ),
                                            ],
                                            vec![],
                                            Some(vec![s_return(e_bool(false))]),
                                        ),
                                    ]),
                                ),
                            ]),
                        ),
                    ]),
                ),
            ]),
        ),
        s_assign("hours", e_cast(CastType::Int, var("h"))),
        s_assign("minutes", e_cast(CastType::Int, var("m"))),
        s_assign("seconds", e_cast(CastType::Int, var("sec"))),
        s_if(
            e_binop(
                e_binop(
                    e_binop(var("minutes"), BinOp::Gt, e_int(59)),
                    BinOp::Or,
                    e_binop(var("seconds"), BinOp::Gt, e_int(59)),
                ),
                BinOp::Or,
                e_binop(
                    e_binop(
                        var("hours"),
                        BinOp::Gt,
                        e_ternary(var("permissive"), e_int(99), e_int(24)),
                    ),
                    BinOp::Or,
                    e_binop(
                        e_binop(var("permissive"), BinOp::StrictEq, e_bool(false)),
                        BinOp::And,
                        e_binop(
                            e_binop(var("hours"), BinOp::StrictEq, e_int(24)),
                            BinOp::And,
                            e_binop(var("minutes"), BinOp::StrictNotEq, e_int(0)),
                        ),
                    ),
                ),
            ),
            vec![s_return(e_bool(false))],
            vec![],
            None,
        ),
        s_assign(
            "offset",
            e_binop(
                e_binop(
                    e_binop(var("hours"), BinOp::Mul, e_int(3600)),
                    BinOp::Add,
                    e_binop(
                        e_binop(var("minutes"), BinOp::Mul, e_int(60)),
                        BinOp::Add,
                        var("seconds"),
                    ),
                ),
                BinOp::Mul,
                e_ternary(
                    e_binop(var("sign"), BinOp::StrictEq, e_str("-")),
                    e_int(-1),
                    e_int(1),
                ),
            ),
        ),
        s_assign("hs", e_cast(CastType::String, var("hours"))),
        s_if(
            e_binop(len_call("hs"), BinOp::Lt, e_int(2)),
            vec![s_assign("hs", e_concat(e_str("0"), var("hs")))],
            vec![],
            None,
        ),
        s_assign("ms", e_cast(CastType::String, var("minutes"))),
        s_if(
            e_binop(len_call("ms"), BinOp::Lt, e_int(2)),
            vec![s_assign("ms", e_concat(e_str("0"), var("ms")))],
            vec![],
            None,
        ),
        s_assign(
            "label",
            e_concat(
                e_concat(e_concat(var("sign"), var("hs")), e_str(":")),
                var("ms"),
            ),
        ),
        s_if(
            e_binop(var("seconds"), BinOp::Gt, e_int(0)),
            vec![s_assign(
                "label",
                e_concat(
                    e_concat(var("label"), e_str(":")),
                    call("sprintf", vec![e_str("%02d"), var("seconds")]),
                ),
            )],
            vec![],
            None,
        ),
        s_return(e_array(vec![var("offset"), var("label")])),
    ];
    let mut built = method(
        "__elephc_zone_offset_parts",
        vec![
            ("text".to_string(), Some(TypeExpr::Str), None, false),
            ("permissive".to_string(), Some(TypeExpr::Bool), Some(e_bool(false)), false),
        ],
        Some(t_mixed()),
        body,
    );
    built.is_static = true;
    built
}

/// Builds `DateTime::__elephc_abbreviation_offsets(): array`.
///
/// The table is PHP's `listAbbreviations()` order reduced to the first row's fixed offset.
/// `abbreviations.data` is the bridge crate's embedded tzdb snapshot; the compiler reads it
/// directly so a date-only program does not link `libelephc_tz.a`.
pub(super) fn datetime_abbreviation_offsets() -> crate::parser::ast::ClassMethod {
    let entries = abbreviation_entries()
        .into_iter()
        .map(|(abbreviation, offset)| (e_str(&abbreviation), e_int(offset)))
        .collect();
    let mut built = method(
        "__elephc_abbreviation_offsets",
        Vec::new(),
        Some(TypeExpr::AssocArray {
            key: Box::new(TypeExpr::Str),
            value: Box::new(TypeExpr::Int),
        }),
        vec![s_return(e_array_assoc(entries))],
    );
    built.is_static = true;
    built
}

/// Returns each abbreviation with the fixed offset of its first tzdb row, uppercased.
fn abbreviation_entries() -> Vec<(String, i64)> {
    crate::date_time_zone::abbreviation_offsets()
}

/// Builds `DateTime::__elephc_timezone_ids(): array`.
pub(super) fn datetime_timezone_ids() -> crate::parser::ast::ClassMethod {
    // Timelib accepts the backward-compatible links too (`Etc/GMT+1`, `US/Eastern`,
    // `Europe/Kiev`, ...), so the constructor/parser validation must use the superset.
    let entries = super::super::timezone_ids::TIMEZONE_IDENTIFIERS_WITH_BC
        .iter()
        .map(|id| e_str(id))
        .collect();
    let mut built = method(
        "__elephc_timezone_ids",
        Vec::new(),
        Some(t_array_of(TypeExpr::Str)),
        vec![s_return(e_array(entries))],
    );
    built.is_static = true;
    built
}

/// `array<T>` for the internal helpers' return type.
fn t_array_of(inner: TypeExpr) -> TypeExpr {
    TypeExpr::Array(Box::new(inner))
}

/// `mixed` for the helpers that return a tuple or `false`.
fn t_mixed() -> TypeExpr {
    crate::synthetic_class::t_mixed()
}

/// The `-1` subscript used by `substr($s, -1, 1)`.
fn e_neg_one() -> crate::parser::ast::Expr {
    crate::synthetic_class::e_neg(crate::synthetic_class::e_int(1))
}
