//! Purpose:
//! AST-built bodies for `gettimeofday`; the `*_SRC` strings are
//! test-only transcribed oracles.
//!
//! Called from:
//! - DateTime procedural helper method assembly.
//!
//! Key details:
//! - `date_parse` lives in `super::resolve`.

use super::*;

/// PHP source backing `gettimeofday()`. Returns PHP's `[sec, usec, minuteswest, dsttime]` array, or
/// a float (seconds + fractional) when `$as_float` is true. `usec` is derived from `microtime(true)`
/// (so sub-microsecond precision may vary); `minuteswest`/`dsttime` come from the default zone's
/// current UTC offset (`date("Z")`) and DST flag (`date("I")`). Uses `(int)` casts on the
/// `microtime()` float and `intval()` on the `date()` strings.
#[cfg(test)]
pub(super) const GETTIMEOFDAY_SRC: &str = r#"<?php
$mt = microtime(true);
if ($as_float) {
    return $mt;
}
$sec = (int)$mt;
$usec = (int)(($mt - $sec) * 1000000.0);
$z = intval(date("Z"));
$mw = intdiv(-$z, 60);
$dst = intval(date("I"));
return ["sec" => $sec, "usec" => $usec, "minuteswest" => $mw, "dsttime" => $dst];
"#;

/// Builds the internal static `__elephc_gettimeofday($as_float = false)` method on `DateTime` backing
/// the `gettimeofday()` procedural function (the name resolver desugars the call to it). Returns the
/// component array, or a float when `$as_float` is true. Self-contained AST-built body.
pub(super) fn datetime_gettimeofday() -> ClassMethod {
    let body = super::bodies::gettimeofday();
    ClassMethod {
        type_params: Vec::new(),
        name: "__elephc_gettimeofday".to_string(),
        visibility: Visibility::Public,
        is_static: true,
        is_abstract: false,
        is_final: false,
        has_body: true,
        params: vec![(
            "as_float".to_string(),
            Some(TypeExpr::Bool),
            Some(Expr::new(ExprKind::BoolLiteral(false), dummy())),
            false,
        )],
        param_attributes: Vec::new(),
        variadic: None,
        variadic_by_ref: false,
        variadic_type: None,
        return_type: Some(TypeExpr::Named(Name::unqualified("mixed"))),
        by_ref_return: false,
        body,
        span: dummy(),
        attributes: Vec::new(),
    }
}
