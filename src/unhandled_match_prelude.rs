//! Purpose:
//! Builds the message of php's `UnhandledMatchError` as a prelude declaration.
//!
//! Called from:
//! - `crate::pipeline`, which prepends the declaration when the program holds a `match` without
//!   `default`.
//! - `crate::codegen::lower_inst`, whose unhandled-match throw calls it.
//! - `crate::types::checker::builtin_class_gate`, which registers the error class for it.
//!
//! Key details:
//! - The wording is php-src's: a scalar is spelled out (strings quoted, escaped, cut to
//!   `zend.exception_string_param_max_len`, 15), an enum case is `E::A`, anything else is
//!   named by type.
//! - The throw itself is compiled at the `match`, so its file, line and trace are the match's.
//! - Built as AST, never parsed from PHP source.

use crate::parser::ast::visit::{walk_nodes, Node};
use crate::parser::ast::{BinOp, CastType, Expr, ExprKind, Program, Stmt, TypeExpr};
use crate::optimize::reachability::PreludeInventory;
use crate::synthetic_class::{
    e_binop, e_bool, e_call, e_cast, e_concat, e_index, e_instance_of, e_int, e_null,
    e_post_inc, e_prop, e_str, e_ternary, e_var, function, php_semantics_declarations, s_assign, t_mixed,
    s_expr, s_if, s_return, s_while,
};

/// Reserved helper that words the error of an unmatched subject.
pub const UNHANDLED_MATCH_MESSAGE: &str = "__elephc_unhandled_match_message";

/// The longest string subject php writes whole.
const MAX_STRING: i64 = 15;

/// Returns whether any `match` of `program` has no `default` arm.
pub(crate) fn program_has_open_match(program: &[Stmt]) -> bool {
    let mut open = false;
    walk_nodes(program, &mut |node| {
        if let Node::Expr(expr) = node {
            open |= matches!(&expr.kind, ExprKind::Match { default: None, .. });
        }
    });
    open
}

/// Prepends the helper when the resolved program holds a `match` without `default`.
pub fn inject_if_used(program: Program, inventory: &mut PreludeInventory) -> Program {
    if !program_has_open_match(&program) {
        return program;
    }
    let mut combined = declarations();
    inventory.record_program("unhandled-match", &combined);
    combined.extend(program);
    combined
}

/// Returns the helper declaration.
pub(crate) fn declarations() -> Program {
    php_semantics_declarations(|| vec![message_function()])
}

/// `"Unhandled match case " . $tail`.
fn message(tail: Expr) -> Stmt {
    s_return(e_concat(e_str("Unhandled match case "), tail))
}

/// Builds `__elephc_unhandled_match_message(mixed $v): string`.
fn message_function() -> Stmt {
    let v = || e_var("v");
    let is = |test: &str| e_call(test, vec![e_var("v")]);
    let named = |byte: i64, escape: &str| {
        s_if(
            e_binop(e_var("o"), BinOp::StrictEq, e_int(byte)),
            vec![s_assign("e", e_str(escape))],
            vec![],
            None,
        )
    };
    let mut escape_byte = vec![
        s_assign("c", e_index(v(), e_var("i"))),
        s_assign("o", e_call("ord", vec![e_var("c")])),
        s_assign(
            "e",
            e_ternary(
                e_binop(
                    e_binop(e_var("o"), BinOp::Lt, e_int(32)),
                    BinOp::Or,
                    e_binop(e_var("o"), BinOp::Gt, e_int(126)),
                ),
                e_call("sprintf", vec![e_str("\\x%02X"), e_var("o")]),
                e_var("c"),
            ),
        ),
    ];
    escape_byte.extend([
        named(10, "\\n"),
        named(13, "\\r"),
        named(9, "\\t"),
        named(12, "\\f"),
        named(11, "\\v"),
        named(92, "\\\\"),
        named(27, "\\e"),
        s_assign("out", e_concat(e_var("out"), e_var("e"))),
        s_expr(e_post_inc("i")),
    ]);
    let string_case = vec![
        s_assign("n", e_call("strlen", vec![v()])),
        s_assign("out", e_str("")),
        s_assign("i", e_int(0)),
        s_while(
            e_binop(
                e_binop(e_var("i"), BinOp::Lt, e_var("n")),
                BinOp::And,
                e_binop(e_var("i"), BinOp::Lt, e_int(MAX_STRING)),
            ),
            escape_byte,
        ),
        message(e_concat(
            e_concat(e_str("'"), e_var("out")),
            e_ternary(
                e_binop(e_var("n"), BinOp::Gt, e_int(MAX_STRING)),
                e_str("...'"),
                e_str("'"),
            ),
        )),
    ];
    function(UNHANDLED_MATCH_MESSAGE)
        .param("v", t_mixed())
        .returns(TypeExpr::Str)
        .body(vec![
            s_if(is("is_string"), string_case, vec![], None),
            s_if(
                e_binop(v(), BinOp::StrictEq, e_null()),
                vec![message(e_str("NULL"))],
                vec![],
                None,
            ),
            s_if(
                is("is_bool"),
                vec![message(e_ternary(v(), e_str("true"), e_str("false")))],
                vec![],
                None,
            ),
            s_if(
                is("is_int"),
                vec![message(e_cast(CastType::String, v()))],
                vec![],
                None,
            ),
            // Casting NAN warns, so it is spelled here.
            s_if(
                e_binop(is("is_float"), BinOp::And, is("is_nan")),
                vec![message(e_str("NAN"))],
                vec![],
                None,
            ),
            s_if(
                is("is_float"),
                vec![
                    s_assign("out", e_cast(CastType::String, v())),
                    s_if(
                        e_binop(
                            is("is_finite"),
                            BinOp::And,
                            e_binop(
                                e_call("strpos", vec![e_var("out"), e_str(".")]),
                                BinOp::StrictEq,
                                e_bool(false),
                            ),
                        ),
                        vec![s_assign("out", e_concat(e_var("out"), e_str(".0")))],
                        vec![],
                        None,
                    ),
                    message(e_var("out")),
                ],
                vec![],
                None,
            ),
            s_if(
                e_instance_of(v(), "UnitEnum"),
                vec![message(e_concat(
                    e_concat(e_call("get_class", vec![v()]), e_str("::")),
                    e_prop(v(), "name"),
                ))],
                vec![],
                None,
            ),
            s_if(is("is_resource"), vec![message(e_str("of type resource"))], vec![], None),
            s_assign("out", e_call("get_debug_type", vec![v()])),
            // An anonymous class is named after its parent, without elephc's ordinal.
            s_if(
                e_binop(
                    e_call("strpos", vec![e_var("out"), e_str("class@anonymous")]),
                    BinOp::StrictEq,
                    e_int(0),
                ),
                vec![
                    s_assign("i", e_call("get_parent_class", vec![v()])),
                    s_assign(
                        "out",
                        e_concat(
                            e_ternary(
                                e_binop(e_var("i"), BinOp::StrictEq, e_bool(false)),
                                e_str("class"),
                                e_var("i"),
                            ),
                            e_str("@anonymous"),
                        ),
                    ),
                ],
                vec![],
                None,
            ),
            message(e_concat(e_str("of type "), e_var("out"))),
        ])
        .build()
}
