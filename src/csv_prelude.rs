//! Purpose:
//! Builds the two `fputcsv()` / `fgetcsv()` adapters the native runtime cannot express: a field
//! list that is not all strings, and php's `[null]` for a blank `fgetcsv()` record.
//!
//! Called from:
//! - `crate::backend_gap_prelude::inject_if_used`, which prepends the declarations.
//! - `crate::ir_lower::expr::compat_preludes`, which routes a call to them.
//!
//! Key details:
//! - Parsing, formatting, `$escape` / `$eol` handling and every `ValueError` belong to the native
//!   `fputcsv()` / `fgetcsv()`; the adapters only convert fields and recognise a blank record.
//! - `SplFileObject`'s own methods are never routed here: they call the native functions.
//! - The blank record is recognised by reading its bytes back, so a stream that cannot seek
//!   answers `[""]` for it.
//! - Built as AST, never parsed from PHP source.

use crate::parser::ast::{BinOp, CastType, Program, Stmt, TypeExpr};
use crate::synthetic_class::{
    e_array, e_binop, e_bool, e_call, e_cast, e_index, e_int, e_null, e_str, e_var, function,
    php_semantics_declarations, s_array_push, s_assign, s_expr, s_foreach, s_if, s_return,
};

/// Reserved helper a `fputcsv()` call over fields that are not all strings is routed to.
pub(crate) const FPUTCSV_FULL_NAME: &str = "__elephc_fputcsv_full";

/// Reserved helper post-processing a four- or five-argument `fgetcsv()` call.
pub(crate) const FGETCSV_BLANK_NAME: &str = "__elephc_fgetcsv_blank";

/// Returns the helper declarations for injection.
pub(crate) fn declarations() -> Program {
    php_semantics_declarations(|| vec![decl_fn_fputcsv_full(), decl_fn_fgetcsv_blank()])
}

/// Builds `__elephc_fputcsv_full($stream, $fields, $separator, $enclosure, $escape, $eol)`: the
/// fields converted to strings, then the native `fputcsv()`.
fn decl_fn_fputcsv_full() -> Stmt {
    function(FPUTCSV_FULL_NAME)
        .param_untyped("stream")
        .param_untyped("fields")
        .param_default("separator", TypeExpr::Str, e_str(","))
        .param_default("enclosure", TypeExpr::Str, e_str("\""))
        .param_default("escape", TypeExpr::Str, e_str("\\"))
        .param_default("eol", TypeExpr::Str, e_str("\n"))
        .body(vec![
            s_assign("strings", e_array(Vec::new())),
            s_foreach(
                e_var("fields"),
                None,
                "field",
                vec![s_array_push("strings", e_cast(CastType::String, e_var("field")))],
            ),
            s_return(e_call(
                "fputcsv",
                vec![
                    e_var("stream"),
                    e_var("strings"),
                    e_var("separator"),
                    e_var("enclosure"),
                    e_var("escape"),
                    e_var("eol"),
                ],
            )),
        ])
        .build()
}

/// Builds `__elephc_fgetcsv_blank($start, $row, $stream)`: `$row` as the native `fgetcsv()`
/// answered it from offset `$start`, with a blank record answered as `[null]`.
///
/// The native call stays at the user's call site, so its errors keep that line and frame.
fn decl_fn_fgetcsv_blank() -> Stmt {
    let not_false = |name: &str| e_binop(e_var(name), BinOp::StrictNotEq, e_bool(false));
    let one_empty_field = e_binop(
        e_binop(e_call("count", vec![e_var("row")]), BinOp::StrictEq, e_int(1)),
        BinOp::And,
        e_binop(e_index(e_var("row"), e_int(0)), BinOp::StrictEq, e_str("")),
    );
    function(FGETCSV_BLANK_NAME)
        .param_untyped("start")
        .param_untyped("row")
        .param_untyped("stream")
        .body(vec![
            s_if(
                e_binop(
                    e_binop(not_false("row"), BinOp::And, not_false("start")),
                    BinOp::And,
                    one_empty_field,
                ),
                vec![
                    s_assign("end", e_call("ftell", vec![e_var("stream")])),
                    s_expr(e_call("fseek", vec![e_var("stream"), e_var("start")])),
                    s_assign(
                        "raw",
                        e_call(
                            "fread",
                            vec![e_var("stream"), e_binop(e_var("end"), BinOp::Sub, e_var("start"))],
                        ),
                    ),
                    s_expr(e_call("fseek", vec![e_var("stream"), e_var("end")])),
                    s_if(
                        e_binop(
                            e_call(
                                "rtrim",
                                vec![e_cast(CastType::String, e_var("raw")), e_str("\r\n")],
                            ),
                            BinOp::StrictEq,
                            e_str(""),
                        ),
                        vec![s_return(e_array(vec![e_null()]))],
                        vec![],
                        None,
                    ),
                ],
                vec![],
                None,
            ),
            s_return(e_var("row")),
        ])
        .build()
}
