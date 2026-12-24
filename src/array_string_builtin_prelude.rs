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
//! - The helpers bind their operands as php does, one parameter after the other: refusal first,
//!   then the null deprecation (at the published call site, so it names the caller's line). Direct,
//!   named, spread and callable calls therefore behave alike.
//! - `strict` carries the CALLER's `strict_types`: the prelude itself is coercive, so it could not
//!   otherwise refuse an int as php does in a strict file.
//! - The `$count` twins count what they replace search by search, each later search running over
//!   the text the earlier ones produced: `substr_count()` of a needle over the current text
//!   followed by its replacement. An empty search is skipped, as php skips it.
//! - Built as AST, never parsed from PHP source.

use crate::parser::ast::{BinOp, CastType, Expr, Program, Stmt};
use crate::parser::ast::TypeExpr;
use crate::synthetic_class::{
    e_array, e_binop, e_bool, e_call, e_cast, e_index, e_instance_of, e_int, e_new, e_not, e_null,
    e_null_coalesce, e_post_inc, e_str, e_ternary, e_var, function, php_semantics_declarations,
    s_array_assign, s_assign, s_continue, s_expr, s_foreach, s_if, s_return, s_throw,
};

/// Reserved helper a gradual `str_replace()` is routed to.
pub(crate) const STR_REPLACE_GRADUAL_NAME: &str = "__elephc_str_replace_gradual";

/// The case-insensitive twin, for `str_ireplace()`.
pub(crate) const STR_IREPLACE_GRADUAL_NAME: &str = "__elephc_str_ireplace_gradual";

/// Reserved helper a `str_replace()` with `$count` is routed to.
pub(crate) const STR_REPLACE_COUNT_NAME: &str = "__elephc_str_replace_count";

/// The case-insensitive twin of [`STR_REPLACE_COUNT_NAME`].
pub(crate) const STR_IREPLACE_COUNT_NAME: &str = "__elephc_str_ireplace_count";

/// Reserved helper a gradual `substr_replace()` is routed to.
pub(crate) const SUBSTR_REPLACE_GRADUAL_NAME: &str = "__elephc_substr_replace_gradual";

/// Returns the helper declarations for injection.
pub(crate) fn declarations() -> Program {
    php_semantics_declarations(|| {
        vec![
            str_replace_helper(STR_REPLACE_GRADUAL_NAME, "str_replace", false),
            str_replace_helper(STR_IREPLACE_GRADUAL_NAME, "str_ireplace", false),
            str_replace_helper(STR_REPLACE_COUNT_NAME, "str_replace", true),
            str_replace_helper(STR_IREPLACE_COUNT_NAME, "str_ireplace", true),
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

/// Binds one `array|string` parameter as php does: the refusal, then the null deprecation that
/// leaves `$name` as `$null_as`.
pub(crate) fn bind_parameter(
    function: &str,
    position: usize,
    name: &str,
    expected: &str,
    accepts: &[&str],
    null_as: Option<Expr>,
) -> Vec<Stmt> {
    let mut statements = vec![refuse(function, position, name, expected, accepts)];
    if let Some(null_as) = null_as {
        statements.push(s_if(
            is("is_null", name),
            vec![
                s_expr(e_call(
                    "__elephc_builtin_deprecated",
                    vec![e_str(&format!(
                        "{function}(): Passing null to parameter #{position} (${name}) of type \
                         {expected} is deprecated"
                    ))],
                )),
                s_assign(name, null_as),
            ],
            vec![],
            None,
        ));
    }
    statements
}

/// Binds an `array|string` parameter whose null reads as `""`.
pub(crate) fn bind_text_parameter(function: &str, position: usize, name: &str) -> Vec<Stmt> {
    bind_parameter(
        function,
        position,
        name,
        "array|string",
        &["is_string", "is_array", "is_resource"],
        Some(e_str("")),
    )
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

/// `$count += substr_count($text, $needle);`, case-insensitively for `str_ireplace` (ASCII, as
/// php matches it).
fn count_matches(insensitive: bool) -> Stmt {
    let lowered = |name: &str| {
        if insensitive {
            e_call("strtolower", vec![e_var(name)])
        } else {
            e_var(name)
        }
    };
    s_assign(
        "count",
        e_binop(
            e_var("count"),
            BinOp::Add,
            e_call("substr_count", vec![lowered("text"), lowered("needle")]),
        ),
    )
}

/// Builds `str_replace` / `str_ireplace` over any operand shape, filling `$count` when `counting`.
fn str_replace_helper(name: &str, php_name: &str, counting: bool) -> Stmt {
    let insensitive = php_name == "str_ireplace";
    let replace_one = || {
        let replace = s_assign(
            "text",
            e_call(php_name, vec![e_var("needle"), e_var("with"), e_var("text")]),
        );
        if counting {
            vec![count_matches(insensitive), replace]
        } else {
            vec![replace]
        }
    };
    let mut body = Vec::new();
    if counting {
        body.push(s_assign("count", e_int(0)));
    }
    body.extend(bind_text_parameter(php_name, 1, "search"));
    body.extend(bind_text_parameter(php_name, 2, "replace"));
    body.extend(bind_text_parameter(php_name, 3, "subject"));
    body.push(s_if(
        and(e_not(is("is_array", "search")), is("is_array", "replace")),
        vec![throw_type_error(e_str(&format!(
            "{php_name}(): Argument #2 ($replace) must be of type string when argument #1 \
             ($search) is a string"
        )))],
        vec![],
        None,
    ));
    let mut entry = Vec::new();
    let mut entry_args = vec![e_var("search"), e_var("replace"), as_string(e_var("item"))];
    if counting {
        entry.push(s_assign("entry_count", e_int(0)));
        entry_args.push(e_var("entry_count"));
    }
    entry.push(s_array_assign("out", e_var("key"), e_call(name, entry_args)));
    if counting {
        entry.push(s_assign(
            "count",
            e_binop(e_var("count"), BinOp::Add, e_var("entry_count")),
        ));
    }
    body.push(s_if(
        is("is_array", "subject"),
        vec![
            s_assign("out", e_array(vec![])),
            s_foreach(e_var("subject"), Some("key"), "item", entry),
            s_return(e_var("out")),
        ],
        vec![],
        None,
    ));
    body.push(s_assign("text", as_string(e_var("subject"))));
    let mut single = vec![
        s_assign("needle", as_string(e_var("search"))),
        s_assign("with", as_string(e_var("replace"))),
    ];
    single.push(s_if(
        e_binop(e_var("needle"), BinOp::StrictNotEq, e_str("")),
        replace_one(),
        vec![],
        None,
    ));
    single.push(s_return(e_var("text")));
    body.push(s_if(e_not(is("is_array", "search")), single, vec![], None));
    let mut each = vec![
        // php stops converting search and replace entries once nothing is left to search.
        s_if(
            e_binop(e_var("text"), BinOp::StrictEq, e_str("")),
            vec![s_return(e_var("text"))],
            vec![],
            None,
        ),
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
    ];
    each.extend(replace_one());
    body.extend(vec![
        s_assign("replacements", values_or_null("replace")),
        s_assign("position", e_int(0)),
        s_foreach(e_var("search"), None, "candidate", each),
        s_return(e_var("text")),
    ]);
    let builder = function(name)
        .param_untyped("search")
        .param_untyped("replace")
        .param_untyped("subject");
    let builder = if counting {
        builder.param_by_ref_default("count", None, e_null())
    } else {
        builder
    };
    builder
        .param_default("strict", TypeExpr::Bool, e_bool(false))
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
    let mut body = bind_text_parameter(NAME, 1, "string");
    body.extend(bind_text_parameter(NAME, 2, "replace"));
    body.extend(bind_parameter(NAME, 3, "offset", "array|int", &["is_array", "is_int"], Some(e_int(0))));
    body.extend(bind_parameter(NAME, 4, "length", "array|int|null", &["is_array", "is_int", "is_null"], None));
    body.extend(vec![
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
    ]);
    function(SUBSTR_REPLACE_GRADUAL_NAME)
        .param_untyped("string")
        .param_untyped("replace")
        .param_untyped("offset")
        .param_untyped_default("length", e_null())
        .param_default("strict", TypeExpr::Bool, e_bool(false))
        .body(body)
        .build()
}
