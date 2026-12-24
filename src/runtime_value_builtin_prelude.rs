//! Purpose:
//! Builds the helpers that let builtins whose lowering picks a shape from an argument VALUE
//! take that value at run time.
//!
//! Called from:
//! - `crate::backend_gap_prelude::inject_if_used`, which prepends the helpers of the builtins
//!   the program references.
//! - `crate::ir_lower::expr::compat_preludes`, which routes a run-time call to them.
//!
//! Key details:
//! - Each helper binds the run-time value as php does (refusal, then null deprecation) and then
//!   calls the builtin with a literal, so the native fast path and result type stay unchanged.
//!   A callable wrapper reaches the same helper, since it lowers as a direct call.
//! - `strict` carries the CALLER's `strict_types`: the prelude itself is coercive.
//! - Built as AST, never parsed from PHP source.

use crate::names::Name;
use crate::parser::ast::{BinOp, CastType, Expr, ExprKind, Program, Stmt, TypeExpr};
use crate::synthetic_class::{
    e_binop, e_bool, e_call, e_cast, e_instance_of, e_int, e_new, e_not, e_null, e_str, e_ternary,
    e_var, function, php_semantics_declarations, s_assign, s_expr, s_if, s_return, s_throw,
};

/// The builtins served here, each with the helper its run-time calls are routed to.
pub(crate) const HELPERS: &[(&str, &str)] = &[
    ("str_word_count", "__elephc_str_word_count_runtime"),
    ("count_chars", "__elephc_count_chars_runtime"),
    ("array_chunk", "__elephc_array_chunk_runtime"),
    ("array_slice", "__elephc_array_slice_runtime"),
    ("class_implements", "__elephc_class_implements_runtime"),
    ("class_parents", "__elephc_class_parents_runtime"),
    ("class_uses", "__elephc_class_uses_runtime"),
    ("extension_loaded", "__elephc_extension_loaded_runtime"),
    ("phpversion", "__elephc_phpversion_runtime"),
    ("get_loaded_extensions", "__elephc_get_loaded_extensions_runtime"),
    ("function_exists", "__elephc_function_exists_runtime"),
    ("spl_autoload_extensions", "__elephc_spl_autoload_extensions_runtime"),
];

/// Returns the helper serving `builtin`, when it has one.
pub(crate) fn helper_name(builtin: &str) -> Option<&'static str> {
    HELPERS.iter().find(|(name, _)| *name == builtin).map(|(_, helper)| *helper)
}

/// The position and php name of the argument whose value picks the builtin's shape.
fn selector(builtin: &str) -> Option<(usize, &'static str)> {
    Some(match builtin {
        "str_word_count" => (1, "format"),
        "count_chars" => (1, "mode"),
        "array_chunk" => (2, "preserve_keys"),
        "array_slice" => (3, "preserve_keys"),
        "class_implements" | "class_parents" | "class_uses" => (1, "autoload"),
        "extension_loaded" | "phpversion" => (0, "extension"),
        "get_loaded_extensions" => (0, "zend_extensions"),
        "function_exists" => (0, "function"),
        "spl_autoload_extensions" => (0, "file_extensions"),
        _ => return None,
    })
}

/// The helper a direct call of `builtin` with `args` may be routed to: one whose selector
/// argument is not written as a literal, or whose arguments are unpacked. Decided on the AST, so
/// that only the programs that can reach a helper declare it.
pub(crate) fn helper_for_call(builtin: &str, args: &[Expr]) -> Option<&'static str> {
    /// Whether `expr` is written in the source as a value the native lowering reads: a bool or
    /// int for a flag or selector, a string or null for a name.
    fn is_literal(expr: &Expr, name: bool) -> bool {
        match &expr.kind {
            ExprKind::BoolLiteral(_) | ExprKind::IntLiteral(_) => !name,
            ExprKind::StringLiteral(_) | ExprKind::Null => name,
            ExprKind::Assignment { value, .. } => is_literal(value, name),
            _ => false,
        }
    }
    let helper = helper_name(builtin)?;
    // Whether the program declares the named class is only known at lowering.
    if matches!(builtin, "class_implements" | "class_parents" | "class_uses") {
        return Some(helper);
    }
    let (position, name) = selector(builtin)?;
    let spread = args.iter().any(|arg| matches!(arg.kind, ExprKind::Spread(_)));
    let is_name = matches!(
        builtin,
        "extension_loaded" | "phpversion" | "function_exists" | "spl_autoload_extensions"
    );
    let run_time = args.iter().enumerate().any(|(index, arg)| match &arg.kind {
        ExprKind::NamedArg { name: given, value } => given == name && !is_literal(value, is_name),
        _ => index == position && !is_literal(arg, is_name),
    });
    (spread || run_time).then_some(helper)
}

/// Returns the helpers `references` accepts, asked by helper name.
pub(crate) fn declarations(references: impl Fn(&str) -> bool) -> Program {
    php_semantics_declarations(|| {
        HELPERS
            .iter()
            .filter(|(_, helper)| references(helper))
            .map(|(name, helper)| build(name, helper))
            .collect()
    })
}

/// The scalar types a run-time argument is bound to.
#[derive(Clone, Copy, PartialEq)]
enum Scalar {
    Bool,
    Int,
    Text,
}

/// The declared `mixed` of a defaulted parameter: a default alone would type it.
fn mixed() -> TypeExpr {
    TypeExpr::Named(Name::unqualified("mixed"))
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

/// `$name === value`.
fn same(name: &str, value: Expr) -> Expr {
    e_binop(e_var(name), BinOp::StrictEq, value)
}

/// `if ($condition) { return $value; }`
fn return_if(condition: Expr, value: Expr) -> Stmt {
    s_if(condition, vec![s_return(value)], vec![], None)
}

/// What php's TypeError calls the value of `$name`: `true`, `false` or its debug type.
fn given(name: &str) -> Expr {
    e_ternary(
        is("is_bool", name),
        e_ternary(e_var(name), e_str("true"), e_str("false")),
        e_call("get_debug_type", vec![e_var(name)]),
    )
}

/// Binds `$name`, parameter `position` of `function`, to a scalar as php binds it: the
/// TypeError first, then the null deprecation that leaves the type's empty value, then the
/// conversion.
fn bind(function: &str, position: usize, name: &str, kind: Scalar) -> Vec<Stmt> {
    let (expected, exact, empty, cast) = match kind {
        Scalar::Bool => ("bool", "is_bool", e_bool(false), CastType::Bool),
        Scalar::Int => ("int", "is_int", e_int(0), CastType::Int),
        Scalar::Text => ("string", "is_string", e_str(""), CastType::String),
    };
    let object = match kind {
        Scalar::Text => and(
            is("is_object", name),
            or(e_var("strict"), e_not(e_instance_of(e_var(name), "Stringable"))),
        ),
        _ => is("is_object", name),
    };
    let stringable = and(is("is_object", name), e_not(e_var("strict")));
    let strict_stray = and(
        and(e_var("strict"), e_not(is(exact, name))),
        e_not(stringable),
    );
    let mut refused = or(or(is("is_array", name), object), strict_stray);
    if kind == Scalar::Int {
        refused = or(refused, and(is("is_string", name), e_not(is("is_numeric", name))));
    }
    // php shows the declared type, which is nullable for these two.
    let shown = match function {
        "phpversion" | "spl_autoload_extensions" => "?string",
        _ => expected,
    };
    let message = e_binop(
        e_binop(
            e_str(&format!(
                "{function}(): Argument #{position} (${name}) must be of type {shown}, "
            )),
            BinOp::Concat,
            given(name),
        ),
        BinOp::Concat,
        e_str(" given"),
    );
    vec![
        s_if(
            is("is_null", name),
            vec![
                s_if(
                    e_var("strict"),
                    vec![s_throw(e_new(
                        "TypeError",
                        vec![e_str(&format!(
                            "{function}(): Argument #{position} (${name}) must be of type \
                             {expected}, null given"
                        ))],
                    ))],
                    vec![],
                    None,
                ),
                s_expr(e_call(
                    "__elephc_builtin_deprecated",
                    vec![e_str(&format!(
                        "{function}(): Passing null to parameter #{position} (${name}) of type \
                         {expected} is deprecated"
                    ))],
                )),
                s_assign(name, empty),
            ],
            vec![],
            None,
        ),
        s_if(refused, vec![s_throw(e_new("TypeError", vec![message]))], vec![], None),
        s_assign(name, e_cast(cast, e_var(name))),
    ]
}

/// `throw new ValueError($message);`
fn throw_value_error(message: &str) -> Stmt {
    s_throw(e_new("ValueError", vec![e_str(message)]))
}

/// Builds the helper `helper` for `builtin`.
fn build(builtin: &str, helper: &str) -> Stmt {
    let strict = |builder: crate::synthetic_class::FunctionBuilder| {
        builder.param_default("strict", TypeExpr::Bool, e_bool(false))
    };
    let mut body = Vec::new();
    let declaration = match builtin {
        "str_word_count" => {
            body.extend(bind(builtin, 2, "format", Scalar::Int));
            body.push(s_assign(
                "list",
                e_ternary(
                    same("characters", e_null()),
                    e_str(""),
                    e_cast(CastType::String, e_var("characters")),
                ),
            ));
            for format in 0..3 {
                body.push(return_if(
                    same("format", e_int(format)),
                    e_call(builtin, vec![e_var("string"), e_int(format), e_var("list")]),
                ));
            }
            body.push(throw_value_error(
                "str_word_count(): Argument #2 ($format) must be a valid format value",
            ));
            strict(
                function(helper)
                    .param_untyped("string")
                    .param_default("format", mixed(), e_int(0))
                    .param_untyped_default("characters", e_null()),
            )
        }
        "count_chars" => {
            body.extend(bind(builtin, 2, "mode", Scalar::Int));
            for mode in 0..5 {
                body.push(return_if(
                    same("mode", e_int(mode)),
                    e_call(builtin, vec![e_var("string"), e_int(mode)]),
                ));
            }
            body.push(throw_value_error(
                "count_chars(): Argument #2 ($mode) must be between 0 and 4 (inclusive)",
            ));
            strict(function(helper).param_untyped("string").param_default("mode", mixed(), e_int(0)))
        }
        "array_chunk" => {
            body.extend(bind(builtin, 3, "preserve_keys", Scalar::Bool));
            let call = |preserve: bool| {
                e_call(builtin, vec![e_var("array"), e_var("length"), e_bool(preserve)])
            };
            body.push(return_if(e_var("preserve_keys"), call(true)));
            body.push(s_return(call(false)));
            strict(
                function(helper)
                    .param_untyped("array")
                    .param_untyped("length")
                    .param_default("preserve_keys", mixed(), e_bool(false)),
            )
        }
        "array_slice" => {
            body.extend(bind(builtin, 4, "preserve_keys", Scalar::Bool));
            let call = |preserve: bool| {
                e_call(
                    builtin,
                    vec![e_var("array"), e_var("offset"), e_var("length"), e_bool(preserve)],
                )
            };
            body.push(return_if(e_var("preserve_keys"), call(true)));
            body.push(s_return(call(false)));
            strict(
                function(helper)
                    .param_untyped("array")
                    .param_untyped("offset")
                    .param_default("length", mixed(), e_null())
                    .param_default("preserve_keys", mixed(), e_bool(false)),
            )
        }
        "class_implements" | "class_parents" | "class_uses" => {
            body.extend(bind(builtin, 2, "autoload", Scalar::Bool));
            let call =
                |autoload: bool| e_call(builtin, vec![e_var("object_or_class"), e_bool(autoload)]);
            body.push(s_if(
                and(
                    e_not(is("is_object", "object_or_class")),
                    e_not(is("is_string", "object_or_class")),
                ),
                vec![s_throw(e_new(
                    "TypeError",
                    vec![e_binop(
                        e_binop(
                            e_str(&format!(
                                "{builtin}(): Argument #1 ($object_or_class) must be of type \
                                 object|string, "
                            )),
                            BinOp::Concat,
                            given("object_or_class"),
                        ),
                        BinOp::Concat,
                        e_str(" given"),
                    )],
                ))],
                vec![],
                None,
            ));
            body.push(s_if(
                e_var("autoload"),
                vec![s_assign("relations", call(true))],
                vec![],
                Some(vec![s_assign("relations", call(false))]),
            ));
            body.push(s_if(
                same("relations", e_bool(false)),
                vec![s_expr(e_call(
                    "__elephc_builtin_warning",
                    vec![e_binop(
                        e_binop(
                            e_binop(
                                e_str(&format!("{builtin}(): Class ")),
                                BinOp::Concat,
                                e_var("object_or_class"),
                            ),
                            BinOp::Concat,
                            e_str(" does not exist"),
                        ),
                        BinOp::Concat,
                        e_ternary(e_var("autoload"), e_str(" and could not be loaded"), e_str("")),
                    )],
                ))],
                vec![],
                None,
            ));
            body.push(s_return(e_var("relations")));
            strict(
                function(helper)
                    .param_untyped("object_or_class")
                    .param_default("autoload", mixed(), e_bool(true)),
            )
        }
        "extension_loaded" => {
            body.extend(bind(builtin, 1, "extension", Scalar::Text));
            body.push(s_return(e_call(builtin, vec![e_var("extension")])));
            strict(function(helper).param_untyped("extension"))
        }
        "phpversion" => {
            body.push(return_if(same("extension", e_null()), e_call(builtin, vec![])));
            body.extend(bind(builtin, 1, "extension", Scalar::Text));
            body.push(s_return(e_call(builtin, vec![e_var("extension")])));
            strict(function(helper).param_untyped_default("extension", e_null()))
        }
        "get_loaded_extensions" => {
            body.extend(bind(builtin, 1, "zend_extensions", Scalar::Bool));
            body.push(return_if(e_var("zend_extensions"), e_call(builtin, vec![e_bool(true)])));
            body.push(s_return(e_call(builtin, vec![e_bool(false)])));
            strict(function(helper).param_default("zend_extensions", mixed(), e_bool(false)))
        }
        "function_exists" => {
            body.extend(bind(builtin, 1, "function", Scalar::Text));
            body.push(s_return(e_call(builtin, vec![e_var("function")])));
            strict(function(helper).param_untyped("function"))
        }
        _ => {
            body.push(return_if(same("file_extensions", e_null()), e_call(builtin, vec![])));
            body.extend(bind(builtin, 1, "file_extensions", Scalar::Text));
            body.push(s_return(e_call(builtin, vec![e_var("file_extensions")])));
            strict(function(helper).param_untyped_default("file_extensions", e_null()))
        }
    };
    declaration.body(body).build()
}
