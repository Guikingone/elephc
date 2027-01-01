//! Purpose:
//! Synthetic AST implementation of `DateTimeInterface::diff`.
//!
//! Called from:
//! - Shared DateTime method assembly.
//!
//! Key details:
//! - A port of timelib's `timelib_diff()`: wall-clock fields are subtracted, then normalized with
//!   the month lengths counted from the EARLIER date when the interval is inverted and back from
//!   the later one otherwise, so `diff()` into the past and into the future can differ by days.
//! - Two dates in the same named zone compare their wall clocks and adjust for a UTC offset change
//!   between them; every other pair compares instants.

use super::*;
use crate::parser::ast::CastType;
use crate::synthetic_class::{
    e_binop, e_bool, e_call, e_cast, e_float, e_index, e_int, e_method_call, e_neg, e_new, e_not,
    e_self_call, e_str, e_ternary, e_this, e_this_prop, e_var, s_assign, s_expr, s_if,
    s_prop_assign, s_return, s_while,
};

/// PHP form of `diff()`, the test-only transcribed oracle of `diff_body()`.
#[cfg(test)]
pub(super) const DIFF_SRC: &str = r#"<?php
$iv = new DateInterval("P0D");
$one = $this->timestamp;
$ous = $this->microsecond;
$ozone = $this->timezone_name;
$two = $targetObject->getTimestamp();
$tus = $targetObject->getMicrosecond();
$tzone = $targetObject->getTimezone()->getName();
$tz = $targetObject->getOffset();
$oz = $this->getOffset();
$osign = $ozone[0] === "+" || $ozone[0] === "-";
$tsign = $tzone[0] === "+" || $tzone[0] === "-";
$fixed = $osign || $this->__elephc_fixed_zone;
$same = !$fixed && $ozone === $tzone;
$wall = $same || ($fixed && $osign === $tsign && $oz === $tz
    && ($tsign || ($tzone !== "UTC" && self::__elephc_abbr_offset($tzone) !== -2147483648)));
$from = $wall ? $one + $oz : $one;
$to = $wall ? $two + $tz : $two;
$invert = 0;
if ($from > $to || ($from === $to && $ous > $tus)) {
    $swap = $one; $one = $two; $two = $swap;
    $swap = $ous; $ous = $tus; $tus = $swap;
    $swap = $oz; $oz = $tz; $tz = $swap;
    $invert = 1;
}
$osod = (($one + $oz) % 86400 + 86400) % 86400;
$tsod = (($two + $tz) % 86400 + 86400) % 86400;
$oday = intdiv($one + $oz - $osod, 86400);
$tday = intdiv($two + $tz - $tsod, 86400);
$op = explode(" ", gmdate("Y n j", $one + $oz));
$tp = explode(" ", gmdate("Y n j", $two + $tz));
$y = (int) $tp[0] - (int) $op[0];
$m = (int) $tp[1] - (int) $op[1];
$d = (int) $tp[2] - (int) $op[2];
if ($wall) {
    $days = $tday - $oday;
    if ($days > 0 && ($tsod < $osod || ($tsod === $osod && $tus < $ous))) { $days = $days - 1; }
} else {
    $days = intdiv($two - $one, 86400);
}
$corr = $tz - $oz;
$secs = $tsod - $osod;
if (!$same) { $secs = $secs - $corr; }
if ($two < $one) {
    $secs = abs($tsod % 3600 - $osod % 3600 - $corr);
    $invert = 1 - $invert;
}
$frac = $tus - $ous;
if ($frac < 0) { $frac = $frac + 1000000; $secs = $secs - 1; }
$rem = ($secs % 86400 + 86400) % 86400;
$d = $d + intdiv($secs - $rem, 86400);
$h = intdiv($rem, 3600);
$i = intdiv($rem % 3600, 60);
$s = $rem % 60;
if ($m < 0) { $m = $m + 12; $y = $y - 1; }
$base = $invert === 1 ? $op : $tp;
$by = (int) $base[0];
$bm = (int) $base[1];
while ($d < 0) {
    if ($invert === 0) {
        $bm = $bm - 1;
        if ($bm < 1) { $bm = 12; $by = $by - 1; }
    }
    if ($bm === 2) {
        $d = $d + (($by % 4 === 0 && $by % 100 !== 0) || $by % 400 === 0 ? 29 : 28);
    } else {
        $d = $d + ($bm === 4 || $bm === 6 || $bm === 9 || $bm === 11 ? 30 : 31);
    }
    $m = $m - 1;
    if ($invert === 1) {
        $bm = $bm + 1;
        if ($bm > 12) { $bm = 1; $by = $by + 1; }
    }
}
if ($m < 0) { $m = $m + 12; $y = $y - 1; }
if ($same) {
    $saved = date_default_timezone_get();
    __elephc_date_default_timezone_set(self::__elephc_display_timezone($ozone, false));
    $odst = date("I", $one);
    $tdst = date("I", $two);
    if ($odst === "1" && $tdst === "0") {
        if ($two - $one + $corr < 86400) {
            $h = $h - intdiv($corr, 3600);
            $i = $i - intdiv($corr % 3600, 60);
        }
    } elseif ($odst === "0" && $tdst === "1") {
        $lo = $two - 86400;
        $hi = $two;
        if ((int) date("Z", $lo) !== $tz) {
            while ($hi - $lo > 1) {
                $mid = $lo + intdiv($hi - $lo, 2);
                if ((int) date("Z", $mid) === $tz) { $hi = $mid; } else { $lo = $mid; }
            }
            if (!($one + 86400 > $hi && $one + 86400 <= $hi + $corr) && ($two - $one + $corr) % 86400 > $two - $hi) {
                $h = $h - intdiv($corr, 3600);
                $i = $i - intdiv($corr % 3600, 60);
            }
        }
    } elseif ($two - $one >= 86400 && $tz < 0) {
        $lo = $two;
        $hi = $two - $tz;
        $off = (int) date("Z", $hi);
        if ($off !== $tz) {
            while ($hi - $lo > 1) {
                $mid = $lo + intdiv($hi - $lo, 2);
                if ((int) date("Z", $mid) === $off) { $hi = $mid; } else { $lo = $mid; }
            }
            if ($two >= $hi - $oz + $off) { $d = $d - 1; $h = 24; }
        }
    }
    __elephc_date_default_timezone_set($saved);
}
$iv->y = $y;
$iv->m = $m;
$iv->d = $d;
$iv->h = $h;
$iv->i = $i;
$iv->s = $s;
$iv->f = $frac / 1000000.0;
$iv->invert = $absolute ? 0 : $invert;
$iv->days = $days;
return $iv;
"#;

/// `DateTimeInterface::diff(DateTimeInterface $target, bool $absolute = false): DateInterval`.
///
/// `$absolute` only clears the `invert` flag: the days keep the count of the inverted interval.
pub(super) fn datetime_diff_method() -> ClassMethod {
    method(
        "diff",
        vec![
            (
                "targetObject".to_string(),
                Some(TypeExpr::Named(Name::unqualified("DateTimeInterface"))),
                None,
                false,
            ),
            (
                "absolute".to_string(),
                Some(TypeExpr::Bool),
                Some(Expr::new(ExprKind::BoolLiteral(false), dummy())),
                false,
            ),
        ],
        Some(TypeExpr::Named(Name::unqualified("DateInterval"))),
        diff_body(),
    )
}

/// Reproduces `DIFF_SRC`.
///
/// The transition searches bisect one day (or one offset) of the zone, and only run when the two
/// dates lie on different sides of an offset change.
pub(super) fn diff_body() -> Vec<Stmt> {
    vec![
        s_assign("iv", e_new("DateInterval", vec![e_str("P0D")])),
        s_assign("one", e_this_prop("timestamp")),
        s_assign("ous", e_this_prop("microsecond")),
        s_assign("ozone", e_this_prop("timezone_name")),
        s_assign("two", e_method_call(e_var("targetObject"), "getTimestamp", vec![])),
        s_assign("tus", e_method_call(e_var("targetObject"), "getMicrosecond", vec![])),
        s_assign("tzone", e_method_call(e_method_call(e_var("targetObject"), "getTimezone", vec![]), "getName", vec![])),
        s_assign("tz", e_method_call(e_var("targetObject"), "getOffset", vec![])),
        s_assign("oz", e_method_call(e_this(), "getOffset", vec![])),
        s_assign("osign", e_binop(e_binop(e_index(e_var("ozone"), e_int(0)), BinOp::StrictEq, e_str("+")), BinOp::Or, e_binop(e_index(e_var("ozone"), e_int(0)), BinOp::StrictEq, e_str("-")))),
        s_assign("tsign", e_binop(e_binop(e_index(e_var("tzone"), e_int(0)), BinOp::StrictEq, e_str("+")), BinOp::Or, e_binop(e_index(e_var("tzone"), e_int(0)), BinOp::StrictEq, e_str("-")))),
        s_assign("fixed", e_binop(e_var("osign"), BinOp::Or, e_this_prop("__elephc_fixed_zone"))),
        s_assign("same", e_binop(e_not(e_var("fixed")), BinOp::And, e_binop(e_var("ozone"), BinOp::StrictEq, e_var("tzone")))),
        s_assign("wall", e_binop(e_var("same"), BinOp::Or, e_binop(e_binop(e_binop(e_var("fixed"), BinOp::And, e_binop(e_var("osign"), BinOp::StrictEq, e_var("tsign"))), BinOp::And, e_binop(e_var("oz"), BinOp::StrictEq, e_var("tz"))), BinOp::And, e_binop(e_var("tsign"), BinOp::Or, e_binop(e_binop(e_var("tzone"), BinOp::StrictNotEq, e_str("UTC")), BinOp::And, e_binop(e_self_call("__elephc_abbr_offset", vec![e_var("tzone")]), BinOp::StrictNotEq, e_neg(e_int(2147483648)))))))),
        s_assign("from", e_ternary(e_var("wall"), e_binop(e_var("one"), BinOp::Add, e_var("oz")), e_var("one"))),
        s_assign("to", e_ternary(e_var("wall"), e_binop(e_var("two"), BinOp::Add, e_var("tz")), e_var("two"))),
        s_assign("invert", e_int(0)),
        s_if(
            e_binop(e_binop(e_var("from"), BinOp::Gt, e_var("to")), BinOp::Or, e_binop(e_binop(e_var("from"), BinOp::StrictEq, e_var("to")), BinOp::And, e_binop(e_var("ous"), BinOp::Gt, e_var("tus")))),
            vec![
                s_assign("swap", e_var("one")),
                s_assign("one", e_var("two")),
                s_assign("two", e_var("swap")),
                s_assign("swap", e_var("ous")),
                s_assign("ous", e_var("tus")),
                s_assign("tus", e_var("swap")),
                s_assign("swap", e_var("oz")),
                s_assign("oz", e_var("tz")),
                s_assign("tz", e_var("swap")),
                s_assign("invert", e_int(1)),
            ],
            vec![],
            None,
        ),
        s_assign("osod", e_binop(e_binop(e_binop(e_binop(e_var("one"), BinOp::Add, e_var("oz")), BinOp::Mod, e_int(86400)), BinOp::Add, e_int(86400)), BinOp::Mod, e_int(86400))),
        s_assign("tsod", e_binop(e_binop(e_binop(e_binop(e_var("two"), BinOp::Add, e_var("tz")), BinOp::Mod, e_int(86400)), BinOp::Add, e_int(86400)), BinOp::Mod, e_int(86400))),
        s_assign("oday", e_call("intdiv", vec![e_binop(e_binop(e_var("one"), BinOp::Add, e_var("oz")), BinOp::Sub, e_var("osod")), e_int(86400)])),
        s_assign("tday", e_call("intdiv", vec![e_binop(e_binop(e_var("two"), BinOp::Add, e_var("tz")), BinOp::Sub, e_var("tsod")), e_int(86400)])),
        s_assign("op", e_call("explode", vec![e_str(" "), e_call("gmdate", vec![e_str("Y n j"), e_binop(e_var("one"), BinOp::Add, e_var("oz"))])])),
        s_assign("tp", e_call("explode", vec![e_str(" "), e_call("gmdate", vec![e_str("Y n j"), e_binop(e_var("two"), BinOp::Add, e_var("tz"))])])),
        s_assign("y", e_binop(e_cast(CastType::Int, e_index(e_var("tp"), e_int(0))), BinOp::Sub, e_cast(CastType::Int, e_index(e_var("op"), e_int(0))))),
        s_assign("m", e_binop(e_cast(CastType::Int, e_index(e_var("tp"), e_int(1))), BinOp::Sub, e_cast(CastType::Int, e_index(e_var("op"), e_int(1))))),
        s_assign("d", e_binop(e_cast(CastType::Int, e_index(e_var("tp"), e_int(2))), BinOp::Sub, e_cast(CastType::Int, e_index(e_var("op"), e_int(2))))),
        s_if(
            e_var("wall"),
            vec![
                s_assign("days", e_binop(e_var("tday"), BinOp::Sub, e_var("oday"))),
                s_if(
                    e_binop(e_binop(e_var("days"), BinOp::Gt, e_int(0)), BinOp::And, e_binop(e_binop(e_var("tsod"), BinOp::Lt, e_var("osod")), BinOp::Or, e_binop(e_binop(e_var("tsod"), BinOp::StrictEq, e_var("osod")), BinOp::And, e_binop(e_var("tus"), BinOp::Lt, e_var("ous"))))),
                    vec![
                        s_assign("days", e_binop(e_var("days"), BinOp::Sub, e_int(1))),
                    ],
                    vec![],
                    None,
                ),
            ],
            vec![],
            Some(vec![
            s_assign("days", e_call("intdiv", vec![e_binop(e_var("two"), BinOp::Sub, e_var("one")), e_int(86400)])),
        ]),
        ),
        s_assign("corr", e_binop(e_var("tz"), BinOp::Sub, e_var("oz"))),
        s_assign("secs", e_binop(e_var("tsod"), BinOp::Sub, e_var("osod"))),
        s_if(
            e_not(e_var("same")),
            vec![
                s_assign("secs", e_binop(e_var("secs"), BinOp::Sub, e_var("corr"))),
            ],
            vec![],
            None,
        ),
        s_if(
            e_binop(e_var("two"), BinOp::Lt, e_var("one")),
            vec![
                s_assign("secs", e_call("abs", vec![e_binop(e_binop(e_binop(e_var("tsod"), BinOp::Mod, e_int(3600)), BinOp::Sub, e_binop(e_var("osod"), BinOp::Mod, e_int(3600))), BinOp::Sub, e_var("corr"))])),
                s_assign("invert", e_binop(e_int(1), BinOp::Sub, e_var("invert"))),
            ],
            vec![],
            None,
        ),
        s_assign("frac", e_binop(e_var("tus"), BinOp::Sub, e_var("ous"))),
        s_if(
            e_binop(e_var("frac"), BinOp::Lt, e_int(0)),
            vec![
                s_assign("frac", e_binop(e_var("frac"), BinOp::Add, e_int(1000000))),
                s_assign("secs", e_binop(e_var("secs"), BinOp::Sub, e_int(1))),
            ],
            vec![],
            None,
        ),
        s_assign("rem", e_binop(e_binop(e_binop(e_var("secs"), BinOp::Mod, e_int(86400)), BinOp::Add, e_int(86400)), BinOp::Mod, e_int(86400))),
        s_assign("d", e_binop(e_var("d"), BinOp::Add, e_call("intdiv", vec![e_binop(e_var("secs"), BinOp::Sub, e_var("rem")), e_int(86400)]))),
        s_assign("h", e_call("intdiv", vec![e_var("rem"), e_int(3600)])),
        s_assign("i", e_call("intdiv", vec![e_binop(e_var("rem"), BinOp::Mod, e_int(3600)), e_int(60)])),
        s_assign("s", e_binop(e_var("rem"), BinOp::Mod, e_int(60))),
        s_if(
            e_binop(e_var("m"), BinOp::Lt, e_int(0)),
            vec![
                s_assign("m", e_binop(e_var("m"), BinOp::Add, e_int(12))),
                s_assign("y", e_binop(e_var("y"), BinOp::Sub, e_int(1))),
            ],
            vec![],
            None,
        ),
        s_assign("base", e_ternary(e_binop(e_var("invert"), BinOp::StrictEq, e_int(1)), e_var("op"), e_var("tp"))),
        s_assign("by", e_cast(CastType::Int, e_index(e_var("base"), e_int(0)))),
        s_assign("bm", e_cast(CastType::Int, e_index(e_var("base"), e_int(1)))),
        s_while(e_binop(e_var("d"), BinOp::Lt, e_int(0)), vec![
            s_if(
                e_binop(e_var("invert"), BinOp::StrictEq, e_int(0)),
                vec![
                    s_assign("bm", e_binop(e_var("bm"), BinOp::Sub, e_int(1))),
                    s_if(
                        e_binop(e_var("bm"), BinOp::Lt, e_int(1)),
                        vec![
                            s_assign("bm", e_int(12)),
                            s_assign("by", e_binop(e_var("by"), BinOp::Sub, e_int(1))),
                        ],
                        vec![],
                        None,
                    ),
                ],
                vec![],
                None,
            ),
            s_if(
                e_binop(e_var("bm"), BinOp::StrictEq, e_int(2)),
                vec![
                    s_assign("d", e_binop(e_var("d"), BinOp::Add, e_ternary(e_binop(e_binop(e_binop(e_binop(e_var("by"), BinOp::Mod, e_int(4)), BinOp::StrictEq, e_int(0)), BinOp::And, e_binop(e_binop(e_var("by"), BinOp::Mod, e_int(100)), BinOp::StrictNotEq, e_int(0))), BinOp::Or, e_binop(e_binop(e_var("by"), BinOp::Mod, e_int(400)), BinOp::StrictEq, e_int(0))), e_int(29), e_int(28)))),
                ],
                vec![],
                Some(vec![
                s_assign("d", e_binop(e_var("d"), BinOp::Add, e_ternary(e_binop(e_binop(e_binop(e_binop(e_var("bm"), BinOp::StrictEq, e_int(4)), BinOp::Or, e_binop(e_var("bm"), BinOp::StrictEq, e_int(6))), BinOp::Or, e_binop(e_var("bm"), BinOp::StrictEq, e_int(9))), BinOp::Or, e_binop(e_var("bm"), BinOp::StrictEq, e_int(11))), e_int(30), e_int(31)))),
            ]),
            ),
            s_assign("m", e_binop(e_var("m"), BinOp::Sub, e_int(1))),
            s_if(
                e_binop(e_var("invert"), BinOp::StrictEq, e_int(1)),
                vec![
                    s_assign("bm", e_binop(e_var("bm"), BinOp::Add, e_int(1))),
                    s_if(
                        e_binop(e_var("bm"), BinOp::Gt, e_int(12)),
                        vec![
                            s_assign("bm", e_int(1)),
                            s_assign("by", e_binop(e_var("by"), BinOp::Add, e_int(1))),
                        ],
                        vec![],
                        None,
                    ),
                ],
                vec![],
                None,
            ),
        ]),
        s_if(
            e_binop(e_var("m"), BinOp::Lt, e_int(0)),
            vec![
                s_assign("m", e_binop(e_var("m"), BinOp::Add, e_int(12))),
                s_assign("y", e_binop(e_var("y"), BinOp::Sub, e_int(1))),
            ],
            vec![],
            None,
        ),
        s_if(
            e_var("same"),
            vec![
                s_assign("saved", e_call("date_default_timezone_get", vec![])),
                s_expr(e_call("__elephc_date_default_timezone_set", vec![e_self_call("__elephc_display_timezone", vec![e_var("ozone"), e_bool(false)])])),
                s_assign("odst", e_call("date", vec![e_str("I"), e_var("one")])),
                s_assign("tdst", e_call("date", vec![e_str("I"), e_var("two")])),
                s_if(
                    e_binop(e_binop(e_var("odst"), BinOp::StrictEq, e_str("1")), BinOp::And, e_binop(e_var("tdst"), BinOp::StrictEq, e_str("0"))),
                    vec![
                        s_if(
                            e_binop(e_binop(e_binop(e_var("two"), BinOp::Sub, e_var("one")), BinOp::Add, e_var("corr")), BinOp::Lt, e_int(86400)),
                            vec![
                                s_assign("h", e_binop(e_var("h"), BinOp::Sub, e_call("intdiv", vec![e_var("corr"), e_int(3600)]))),
                                s_assign("i", e_binop(e_var("i"), BinOp::Sub, e_call("intdiv", vec![e_binop(e_var("corr"), BinOp::Mod, e_int(3600)), e_int(60)]))),
                            ],
                            vec![],
                            None,
                        ),
                    ],
                    vec![
                    (e_binop(e_binop(e_var("odst"), BinOp::StrictEq, e_str("0")), BinOp::And, e_binop(e_var("tdst"), BinOp::StrictEq, e_str("1"))), vec![
                        s_assign("lo", e_binop(e_var("two"), BinOp::Sub, e_int(86400))),
                        s_assign("hi", e_var("two")),
                        s_if(
                            e_binop(e_cast(CastType::Int, e_call("date", vec![e_str("Z"), e_var("lo")])), BinOp::StrictNotEq, e_var("tz")),
                            vec![
                                s_while(e_binop(e_binop(e_var("hi"), BinOp::Sub, e_var("lo")), BinOp::Gt, e_int(1)), vec![
                                    s_assign("mid", e_binop(e_var("lo"), BinOp::Add, e_call("intdiv", vec![e_binop(e_var("hi"), BinOp::Sub, e_var("lo")), e_int(2)]))),
                                    s_if(
                                        e_binop(e_cast(CastType::Int, e_call("date", vec![e_str("Z"), e_var("mid")])), BinOp::StrictEq, e_var("tz")),
                                        vec![
                                            s_assign("hi", e_var("mid")),
                                        ],
                                        vec![],
                                        Some(vec![
                                        s_assign("lo", e_var("mid")),
                                    ]),
                                    ),
                                ]),
                                s_if(
                                    e_binop(e_not(e_binop(e_binop(e_binop(e_var("one"), BinOp::Add, e_int(86400)), BinOp::Gt, e_var("hi")), BinOp::And, e_binop(e_binop(e_var("one"), BinOp::Add, e_int(86400)), BinOp::LtEq, e_binop(e_var("hi"), BinOp::Add, e_var("corr"))))), BinOp::And, e_binop(e_binop(e_binop(e_binop(e_var("two"), BinOp::Sub, e_var("one")), BinOp::Add, e_var("corr")), BinOp::Mod, e_int(86400)), BinOp::Gt, e_binop(e_var("two"), BinOp::Sub, e_var("hi")))),
                                    vec![
                                        s_assign("h", e_binop(e_var("h"), BinOp::Sub, e_call("intdiv", vec![e_var("corr"), e_int(3600)]))),
                                        s_assign("i", e_binop(e_var("i"), BinOp::Sub, e_call("intdiv", vec![e_binop(e_var("corr"), BinOp::Mod, e_int(3600)), e_int(60)]))),
                                    ],
                                    vec![],
                                    None,
                                ),
                            ],
                            vec![],
                            None,
                        ),
                    ]),
                    (e_binop(e_binop(e_binop(e_var("two"), BinOp::Sub, e_var("one")), BinOp::GtEq, e_int(86400)), BinOp::And, e_binop(e_var("tz"), BinOp::Lt, e_int(0))), vec![
                        s_assign("lo", e_var("two")),
                        s_assign("hi", e_binop(e_var("two"), BinOp::Sub, e_var("tz"))),
                        s_assign("off", e_cast(CastType::Int, e_call("date", vec![e_str("Z"), e_var("hi")]))),
                        s_if(
                            e_binop(e_var("off"), BinOp::StrictNotEq, e_var("tz")),
                            vec![
                                s_while(e_binop(e_binop(e_var("hi"), BinOp::Sub, e_var("lo")), BinOp::Gt, e_int(1)), vec![
                                    s_assign("mid", e_binop(e_var("lo"), BinOp::Add, e_call("intdiv", vec![e_binop(e_var("hi"), BinOp::Sub, e_var("lo")), e_int(2)]))),
                                    s_if(
                                        e_binop(e_cast(CastType::Int, e_call("date", vec![e_str("Z"), e_var("mid")])), BinOp::StrictEq, e_var("off")),
                                        vec![
                                            s_assign("hi", e_var("mid")),
                                        ],
                                        vec![],
                                        Some(vec![
                                        s_assign("lo", e_var("mid")),
                                    ]),
                                    ),
                                ]),
                                s_if(
                                    e_binop(e_var("two"), BinOp::GtEq, e_binop(e_binop(e_var("hi"), BinOp::Sub, e_var("oz")), BinOp::Add, e_var("off"))),
                                    vec![
                                        s_assign("d", e_binop(e_var("d"), BinOp::Sub, e_int(1))),
                                        s_assign("h", e_int(24)),
                                    ],
                                    vec![],
                                    None,
                                ),
                            ],
                            vec![],
                            None,
                        ),
                    ]),
                ],
                    None,
                ),
                s_expr(e_call("__elephc_date_default_timezone_set", vec![e_var("saved")])),
            ],
            vec![],
            None,
        ),
        s_prop_assign(e_var("iv"), "y", e_var("y")),
        s_prop_assign(e_var("iv"), "m", e_var("m")),
        s_prop_assign(e_var("iv"), "d", e_var("d")),
        s_prop_assign(e_var("iv"), "h", e_var("h")),
        s_prop_assign(e_var("iv"), "i", e_var("i")),
        s_prop_assign(e_var("iv"), "s", e_var("s")),
        s_prop_assign(e_var("iv"), "f", e_binop(e_var("frac"), BinOp::Div, e_float(1000000.0))),
        s_prop_assign(e_var("iv"), "invert", e_ternary(e_var("absolute"), e_int(0), e_var("invert"))),
        s_prop_assign(e_var("iv"), "days", e_var("days")),
        s_return(e_var("iv")),
    ]
}
