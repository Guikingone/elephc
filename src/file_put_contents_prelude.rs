//! Purpose:
//! Builds the helper behind `file_put_contents()` when the data is an array, a stream, an object
//! or a value whose type only the run decides.
//!
//! Called from:
//! - `crate::backend_gap_prelude::inject_if_used`, for a program naming `file_put_contents`.
//! - `crate::ir_lower::expr::compat_preludes`, which routes such a call here.
//!
//! Key details:
//! - The native writer takes a string. php joins an array's elements, copies what a stream still
//!   holds, and writes an object only through `__toString()`: any other object leaves the opened
//!   (and truncated) file empty and answers `false`.
//! - The helper's own `file_put_contents()` call passes a `string`, so it reaches the native
//!   writer and never this helper again.
//! - Built as AST, never parsed from PHP source.

use crate::parser::ast::{BinOp, CastType, Program, TypeExpr};
use crate::synthetic_class::{
    e_binop, e_bool, e_call, e_cast, e_concat, e_instance_of, e_int, e_new_fq, e_not, e_null,
    e_str, e_var, function, php_semantics_declarations, s_assign, s_else_if, s_expr, s_foreach,
    s_if, s_return, s_throw, t_int, t_mixed, t_union,
};

/// Reserved name of the helper.
pub(crate) const FILE_PUT_CONTENTS_VALUE_NAME: &str = "__elephc_file_put_contents_value";

/// Builds `__elephc_file_put_contents_value(string $filename, mixed $data, int $flags = 0,
/// mixed $context = null): int|false`.
pub(crate) fn declarations() -> Program {
    let write = |contents| {
        e_call(
            "file_put_contents",
            vec![e_var("filename"), contents, e_var("flags"), e_var("context")],
        )
    };
    let string_of = |name: &str| e_cast(CastType::String, e_var(name));
    php_semantics_declarations(|| {
        vec![function(FILE_PUT_CONTENTS_VALUE_NAME)
            .param("filename", TypeExpr::Str)
            .param("data", t_mixed())
            .param_default("flags", t_int(), e_int(0))
            .param_default("context", t_mixed(), e_null())
            .returns(t_union(vec![t_int(), TypeExpr::False]))
            .body(vec![
                s_assign("contents", e_str("")),
                s_else_if(
                    vec![
                        (
                            e_call("is_array", vec![e_var("data")]),
                            vec![s_foreach(
                                e_var("data"),
                                None,
                                "piece",
                                vec![s_assign(
                                    "contents",
                                    e_concat(e_var("contents"), string_of("piece")),
                                )],
                            )],
                        ),
                        (
                            e_call("is_resource", vec![e_var("data")]),
                            vec![s_assign(
                                "contents",
                                e_cast(
                                    CastType::String,
                                    e_call("stream_get_contents", vec![e_var("data")]),
                                ),
                            )],
                        ),
                        (
                            e_binop(
                                e_call("gettype", vec![e_var("data")]),
                                BinOp::StrictEq,
                                e_str("resource (closed)"),
                            ),
                            vec![s_throw(e_new_fq(
                                "TypeError",
                                vec![e_str(
                                    "file_put_contents(): supplied resource is not a valid stream resource",
                                )],
                            ))],
                        ),
                    ],
                    Some(vec![
                        s_if(
                            e_binop(
                                e_call("is_object", vec![e_var("data")]),
                                BinOp::And,
                                e_not(e_instance_of(e_var("data"), "Stringable")),
                            ),
                            vec![s_expr(write(e_str(""))), s_return(e_bool(false))],
                            vec![],
                            None,
                        ),
                        s_assign("contents", string_of("data")),
                    ]),
                ),
                s_return(write(e_var("contents"))),
            ])
            .build()]
    })
}
