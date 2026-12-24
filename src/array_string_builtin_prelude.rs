//! Purpose:
//! Builds `str_replace()`, `str_ireplace()` and `substr_replace()` over operands whose shape is
//! only known at run time -- php declares each of them `array|string` -- as prelude declarations.
//!
//! Called from:
//! - `crate::backend_gap_prelude::inject_if_used`, which prepends the declarations when the
//!   program references one of the three builtins.
//! - `crate::ir_lower::expr::compat_preludes`, which routes a call to them.
//!
//! Key details:
//! - The native helpers read one shape each: a string, or a statically typed string array. A
//!   boxed operand reaching them was refused as `array given`.
//! - The last parameter carries the CALLER's `strict_types`: the prelude itself is coercive, so
//!   it could not otherwise refuse an int as php does in a strict file.
//! - A null is deprecated by the caller, at the caller's line, before the call arrives here.
//! - Built as AST, never parsed from PHP source.

use crate::parser::ast::{BinOp, CastType, Expr, Program, Stmt};
use crate::synthetic_class::{
    e_array, e_binop, e_bool, e_call, e_cast, e_index, e_instance_of, e_int, e_new, e_not, e_null,
    e_null_coalesce, e_post_inc, e_str, e_ternary, e_var, function, php_semantics_declarations,
    s_array_assign, s_assign, s_continue, s_expr, s_foreach, s_if, s_return, s_throw,
};

/// Reserved helper a gradual `str_replace()` is routed to.
pub(crate) const STR_REPLACE_GRADUAL_NAME: &str = "__elephc_str_replace_gradual";

/// The case-insensitive twin, for `str_ireplace()`.
pub(crate) const STR_IREPLACE_GRADUAL_NAME: &str = "__elephc_str_ireplace_gradual";

/// Reserved helper a gradual `substr_replace()` is routed to.
pub(crate) const SUBSTR_REPLACE_GRADUAL_NAME: &str = "__elephc_substr_replace_gradual";

/// Returns the helper declarations for injection.
pub(crate) fn declarations() -> Program {
    php_semantics_declarations(|| {
        vec![
            str_replace_gradual(STR_REPLACE_GRADUAL_NAME, "str_replace"),
            str_replace_gradual(STR_IREPLACE_GRADUAL_NAME, "str_ireplace"),
            substr_replace_gradual(),
        ]
    })
}

/// `(string) $value`.
fn as_string(value: Expr) -> Expr {
    e_cast(CastType::String, value)
}

/// `$left && $right`.
fn and(left: Expr, right: Expr) -> Expr {
    e_binop(left, BinOp::And, right)
}

/// `$left || $right`.
fn or(left: Expr, right: Expr) -> Expr {
    e_binop(left, BinOp::Or, right)
}

/// `is_x($name)`.
fn is(predicate: &str, name: &str) -> Expr {
    e_call(predicate, vec![e_var(name)])
}

/// `throw new TypeError($message);`
fn throw_type_error(message: Expr) -> Stmt {
    s_throw(e_new("TypeError", vec![message]))
}

/// Refuses, with php's message, an operand php would not take: an object without
/// `__toString()`, and in a strict file anything that is neither the string, the `$accepts`
/// shapes, nor a resource.
fn refuse(function: &str, position: usize, name: &str, expected: &str, accepts: &[&str]) -> Stmt {
    let stray_object = and(
        is("is_object", name),
        or(e_var("strict"), e_not(e_instance_of(e_var(name), "Stringable"))),
    );
    let mut accepted = is(accepts[0], name);
    for predicate in &accepts[1..] {
        accepted = or(accepted, is(predicate, name));
    }
    let strict_stray = and(e_var("strict"), e_not(or(accepted, is("is_object", name))));
    let message = e_binop(
        e_binop(
            e_str(&format!(
                "{function}(): Argument #{position} (${name}) must be of type {expected}, "
            )),
            BinOp::Concat,
            // php names a boolean by its value in an argument TypeError.
            e_ternary(
                is("is_bool", name),
                e_ternary(e_var(name), e_str("true"), e_str("false")),
                e_call("get_debug_type", vec![e_var(name)]),
            ),
        ),
        BinOp::Concat,
        e_str(" given"),
    );
    s_if(or(stray_object, strict_stray), vec![throw_type_error(message)], vec![], None)
}

/// `is_array($name) ? array_values($name) : null`.
fn values_or_null(name: &str) -> Expr {
    e_ternary(is("is_array", name), e_call("array_values", vec![e_var(name)]), e_null())
}

/// `$values === null ? $scalar : ($values[$position] ?? $missing)`.
fn entry_of(values: &str, scalar: Expr, position: &str, missing: Expr) -> Expr {
    e_ternary(
        e_binop(e_var(values), BinOp::StrictEq, e_null()),
        scalar,
        e_null_coalesce(e_index(e_var(values), e_var(position)), missing),
    )
}

/// Builds `str_replace` / `str_ireplace` over any operand shape.
fn str_replace_gradual(name: &str, php_name: &str) -> Stmt {
    let inner = |search: Expr, replace: Expr, subject: Expr| {
        e_call(php_name, vec![search, replace, subject])
    };
    let mut body = vec![
        refuse(php_name, 1, "search", "array|string", &["is_string", "is_array", "is_resource"]),
        refuse(php_name, 2, "replace", "array|string", &["is_string", "is_array", "is_resource"]),
        refuse(php_name, 3, "subject", "array|string", &["is_string", "is_array", "is_resource"]),
        s_if(
            and(e_not(is("is_array", "search")), is("is_array", "replace")),
            vec![throw_type_error(e_str(&format!(
                "{php_name}(): Argument #2 ($replace) must be of type string when argument #1 \
                 ($search) is a string"
            )))],
            vec![],
            None,
        ),
    ];
    body.push(s_if(
        is("is_array", "subject"),
        vec![
            s_assign("out", e_array(vec![])),
            s_foreach(
                e_var("subject"),
                Some("key"),
                "item",
                vec![s_array_assign(
                    "out",
                    e_var("key"),
                    e_call(
                        name,
                        vec![
                            e_var("search"),
                            e_var("replace"),
                            as_string(e_var("item")),
                            e_bool(false),
                        ],
                    ),
                )],
            ),
            s_return(e_var("out")),
        ],
        vec![],
        None,
    ));
    body.push(s_assign("text", as_string(e_var("subject"))));
    body.push(s_if(
        e_not(is("is_array", "search")),
        vec![
            s_assign("needle", as_string(e_var("search"))),
            s_assign("with", as_string(e_var("replace"))),
            s_return(inner(e_var("needle"), e_var("with"), e_var("text"))),
        ],
        vec![],
        None,
    ));
    body.extend(vec![
        s_assign("replacements", values_or_null("replace")),
        s_assign("position", e_int(0)),
        s_foreach(
            e_var("search"),
            None,
            "candidate",
            vec![
                s_assign("needle", as_string(e_var("candidate"))),
                s_assign(
                    "with",
                    as_string(entry_of("replacements", e_var("replace"), "position", e_str(""))),
                ),
                s_expr(e_post_inc("position")),
                s_if(
                    e_binop(e_var("needle"), BinOp::StrictEq, e_str("")),
                    vec![s_continue(1)],
                    vec![],
                    None,
                ),
                s_assign("text", inner(e_var("needle"), e_var("with"), e_var("text"))),
            ],
        ),
        s_return(e_var("text")),
    ]);
    function(name)
        .param_untyped("search")
        .param_untyped("replace")
        .param_untyped("subject")
        .param_untyped("strict")
        .body(body)
        .build()
}

/// `substr_replace((string) $text, (string) $with, (int) $at[, (int) $count])`.
fn substr_replace_once(text: &str) -> Vec<Stmt> {
    vec![
        s_if(
            e_binop(e_var("count"), BinOp::StrictEq, e_null()),
            vec![s_return(e_call(
                "substr_replace",
                vec![e_var(text), e_var("with"), e_var("at")],
            ))],
            vec![],
            None,
        ),
        s_return(e_call(
            "substr_replace",
            vec![e_var(text), e_var("with"), e_var("at"), e_cast(CastType::Int, e_var("count"))],
        )),
    ]
}

/// Builds `substr_replace` over any operand shape.
fn substr_replace_gradual() -> Stmt {
    const NAME: &str = "substr_replace";
    let single_string_refusal = |position: usize, name: &str| {
        s_if(
            is("is_array", name),
            vec![throw_type_error(e_str(&format!(
                "{NAME}(): Argument #{position} (${name}) cannot be an array when working on a \
                 single string"
            )))],
            vec![],
            None,
        )
    };
    let mut single = vec![
        single_string_refusal(3, "offset"),
        single_string_refusal(4, "length"),
        s_assign("replacements", values_or_null("replace")),
        s_assign("first", e_int(0)),
        s_assign("text", as_string(e_var("string"))),
        s_assign(
            "with",
            as_string(entry_of("replacements", e_var("replace"), "first", e_str(""))),
        ),
        s_assign("at", e_cast(CastType::Int, e_var("offset"))),
        s_assign("count", e_var("length")),
    ];
    single.extend(substr_replace_once("text"));
    let entry = e_call(
        SUBSTR_REPLACE_GRADUAL_NAME,
        vec![
            e_var("text"),
            e_var("with"),
            e_var("at"),
            e_var("count"),
            e_bool(false),
        ],
    );
    let body = vec![
        refuse(NAME, 1, "string", "array|string", &["is_string", "is_array", "is_resource"]),
        refuse(NAME, 2, "replace", "array|string", &["is_string", "is_array", "is_resource"]),
        refuse(NAME, 3, "offset", "array|int", &["is_array", "is_int"]),
        refuse(NAME, 4, "length", "array|int|null", &["is_array", "is_int", "is_null"]),
        s_if(e_not(is("is_array", "string")), single, vec![], None),
        s_assign("replacements", values_or_null("replace")),
        s_assign("offsets", values_or_null("offset")),
        s_assign("lengths", values_or_null("length")),
        s_assign("out", e_array(vec![])),
        s_assign("position", e_int(0)),
        s_foreach(
            e_var("string"),
            Some("key"),
            "item",
            vec![
                s_assign("text", as_string(e_var("item"))),
                s_assign(
                    "with",
                    as_string(entry_of("replacements", e_var("replace"), "position", e_str(""))),
                ),
                s_assign("at", e_cast(CastType::Int, entry_of("offsets", e_var("offset"), "position", e_int(0)))),
                s_assign(
                    "count",
                    entry_of(
                        "lengths",
                        e_var("length"),
                        "position",
                        e_call("strlen", vec![e_var("text")]),
                    ),
                ),
                s_expr(e_post_inc("position")),
                s_array_assign("out", e_var("key"), entry),
            ],
        ),
        s_return(e_var("out")),
    ];
    function(SUBSTR_REPLACE_GRADUAL_NAME)
        .param_untyped("string")
        .param_untyped("replace")
        .param_untyped("offset")
        .param_untyped("length")
        .param_untyped("strict")
        .body(body)
        .build()
}
