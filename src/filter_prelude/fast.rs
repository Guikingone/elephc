//! Purpose:
//! Builds the hot path of `filter_var()`: a scalar value validated by
//! FILTER_VALIDATE_INT, _BOOL, _IP or _DOMAIN with a plain flag word, which is what
//! framework request bags (`ParameterBag::getInt()` / `getBoolean()`) call on every request.
//!
//! Called from:
//! - `crate::filter_prelude::filter_declarations` and `crate::filter_prelude::public`.
//!
//! Key details:
//! - The fast path only reorders work: it ends in the same `__elephc_filter_bridge` and
//!   `__elephc_filter_validation_failed` helpers as the general walk, so the validation
//!   semantics have exactly one implementation (the `elephc_filter` bridge).
//! - Eligibility is decided by `__elephc_filter_fast_flags`: an int options word, or an
//!   array holding only an int `flags` entry (the shape `ParameterBag::filter()` builds),
//!   without REQUIRE_ARRAY/FORCE_ARRAY/THROW_ON_FAILURE. Anything else (default/min_range/
//!   max_range options, array flags, callbacks) returns -1 and takes the general path.
//! - The effective flag word adds REQUIRE_SCALAR exactly like `__elephc_filter_parse_options`
//!   does for a scalar value, so the bridge sees the same flags in both paths.

use crate::parser::ast::{BinOp, Program, Stmt};
use crate::synthetic_class::{
    e_binop, e_bool, e_call, e_const, e_float, e_index, e_int, e_str, e_var,
    function, s_assign, s_if, s_return, t_int, t_mixed,
};

/// Returns the fast-path helper declarations.
pub(super) fn declarations() -> Program {
    vec![fast_flags_decl(), fast_decl()]
}

/// Builds the union of the flag bits the fast path refuses: array shapes and exceptions.
fn refused_flags_union() -> crate::parser::ast::Expr {
    e_binop(
        e_const("FILTER_REQUIRE_ARRAY"),
        BinOp::BitOr,
        e_binop(
            e_const("FILTER_FORCE_ARRAY"),
            BinOp::BitOr,
            e_const("FILTER_THROW_ON_FAILURE"),
        ),
    )
}

/// Builds `__elephc_filter_fast_flags(mixed $options): int`, the effective flag word or -1.
fn fast_flags_decl() -> Stmt {
    let eligible_array = e_binop(
        e_call("is_array", vec![e_var("options")]),
        BinOp::And,
        e_binop(
            e_binop(e_call("count", vec![e_var("options")]), BinOp::StrictEq, e_int(1)),
            BinOp::And,
            e_binop(
                e_call("array_key_exists", vec![e_str("flags"), e_var("options")]),
                BinOp::And,
                e_call("is_int", vec![e_index(e_var("options"), e_str("flags"))]),
            ),
        ),
    );
    function("__elephc_filter_fast_flags")
        .param("options", t_mixed())
        .returns(t_int())
        .body(vec![
            s_assign("flags", e_int(-1)),
            s_if(
                e_call("is_int", vec![e_var("options")]),
                vec![s_assign("flags", e_var("options"))],
                vec![(eligible_array, vec![s_assign("flags", e_index(e_var("options"), e_str("flags")))])],
                Some(vec![s_return(e_int(-1))]),
            ),
            s_if(
                e_binop(
                    e_binop(e_var("flags"), BinOp::BitAnd, refused_flags_union()),
                    BinOp::StrictNotEq,
                    e_int(0),
                ),
                vec![s_return(e_int(-1))],
                vec![],
                None,
            ),
            s_return(e_binop(e_var("flags"), BinOp::BitOr, e_const("FILTER_REQUIRE_SCALAR"))),
        ])
        .build()
}

/// Builds `__elephc_filter_fast(mixed $value, int $filter, int $flags): mixed`.
fn fast_decl() -> Stmt {
    function("__elephc_filter_fast")
        .param("value", t_mixed())
        .param("filter", t_int())
        .param("flags", t_int())
        .returns(t_mixed())
        .body(vec![
            s_assign("string", crate::synthetic_class::e_cast(
                crate::parser::ast::CastType::String,
                e_var("value"),
            )),
            s_if(
                e_binop(e_var("filter"), BinOp::StrictEq, e_int(275)),
                vec![s_return(e_call("__elephc_filter_validate_ip", vec![
                    e_var("string"),
                    e_var("flags"),
                    e_str("filter_var"),
                ]))],
                vec![(
                    e_binop(e_var("filter"), BinOp::StrictEq, e_int(277)),
                    vec![s_return(e_call("__elephc_filter_validate_domain", vec![
                        e_var("string"),
                        e_var("flags"),
                        e_str("filter_var"),
                    ]))],
                )],
                None,
            ),
            s_assign("result", e_call("__elephc_filter_bridge", vec![
                e_var("filter"),
                e_var("flags"),
                e_var("string"),
                e_str(""),
                e_str(""),
                e_int(0),
                e_int(0),
                e_int(0),
                e_float(0.0),
                e_float(0.0),
            ])),
            s_if(
                e_binop(
                    e_binop(e_var("result"), BinOp::StrictEq, e_bool(false)),
                    BinOp::And,
                    e_binop(
                        e_call("elephc_filter_result_kind", vec![]),
                        BinOp::StrictEq,
                        e_int(0),
                    ),
                ),
                vec![s_return(e_call("__elephc_filter_validation_failed", vec![
                    e_var("flags"),
                    e_var("filter"),
                    e_var("string"),
                ]))],
                vec![],
                None,
            ),
            s_return(e_var("result")),
        ])
        .build()
}

