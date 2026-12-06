//! Purpose:
//! Gives a closed world a callable for each builtin a string names when the builtin has no
//! run-time wrapper of its own.
//!
//! Called from:
//! - `crate::pipeline::compile()`, once autoloading has spliced every class file in.
//! - `crate::codegen::lower_inst::callables`, which offers each wrapper under the builtin's name.
//!
//! Key details:
//! - A builtin with a `StaticOnly` or `DirectOnly` policy (`json_encode`, `max`, `implode`) answers
//!   a direct call only. Without an interpreter a name held in a string then ended on
//!   `Call to undefined function <dynamic>()`: twig registers `'json_encode'` as a filter and
//!   `ReflectionCallable` turns it into a closure, which is what `lint:twig` stopped on.
//! - Each wrapper is an ordinary function with the builtin's parameters, taken from its contract,
//!   so a closure over it reflects the same names, count and defaults, and its body is a direct
//!   call. Only the wrappers of names a string literal spells are declared.
//! - Parameters stay untyped: the direct call inside applies the builtin's own coercions.
//! - A builtin taking anything by reference or with a default no literal can spell keeps no
//!   wrapper: the call by name stays the fatal it was.
//! - The helpers are BUILT, never parsed: elephc does not parse PHP source outside tests.

use std::collections::BTreeSet;

use crate::builtins::spec::DefaultSpec;
use crate::errors::CompileError;
use crate::names::Name;
use crate::parser::ast::visit::{walk_nodes, Node};
use crate::parser::ast::{Expr, ExprKind, Program, Stmt, StmtKind};
use crate::span::Span;

/// Inventory group of the wrappers. Forced: lowering reaches them through a name in a string.
pub const GROUP: &str = "builtin_callables";

/// Name fragment of a wrapper, in front of the builtin's name.
const WRAPPER_PREFIX: &str = "__elephc_callable_";

/// Builtins whose checker demands a literal argument, which a wrapper's parameter is not.
const LITERAL_ARGUMENT_BUILTINS: [&str; 6] =
    ["array_chunk", "array_reverse", "array_slice", "class_implements", "class_parents", "class_uses"];

/// Builtins that read their CALLER's frame or class scope. A wrapper has a frame and scope of its
/// own, so its answer would be the wrapper's: `get_called_class` even fails the checker there,
/// since the wrapper sits outside any class -- a bare `'get_called_class'` string in a program
/// (psysh's `CalledClassPass` lists it) stopped the whole build.
const CALLER_SCOPE_BUILTINS: [&str; 5] =
    ["get_called_class", "func_get_args", "func_get_arg", "func_num_args", "get_defined_vars"];

/// Whether `key` (a lower-cased builtin name) reads its caller's frame or scope, which no wrapper can answer.
pub fn is_caller_scope_builtin(key: &str) -> bool {
    CALLER_SCOPE_BUILTINS.contains(&key)
}

/// The builtin name a compiled function answers for, when it is one of these wrappers.
pub fn builtin_name_of_wrapper(function: &str) -> Option<&str> {
    function.strip_prefix(WRAPPER_PREFIX)
}

/// Whether the program carries a prelude callable wrapper for builtin `key`, which is then the one
/// callable a runtime-selected name answers with.
///
/// The wrapper exists only when the builtin has no run-time wrapper contract of its own
/// (`wrapper_of`), so the typed lowering behind the builtin never sees the wrapper's untyped
/// operands: `array_pad` over a boxed list is `unsupported EIR backend feature: array_pad for PHP
/// type Mixed` when the name is wrapped as a builtin, and the prelude wrapper reaches the gradual
/// helper instead. The single predicate every builtin-wrapper selection point asks.
pub fn has_prelude_callable_wrapper<'a>(
    mut function_names: impl Iterator<Item = &'a str>,
    key: &str,
) -> bool {
    let wrapper = format!("{WRAPPER_PREFIX}{key}");
    function_names.any(|name| name.eq_ignore_ascii_case(&wrapper))
}

/// Declares the wrappers of the builtins this program's string literals name, for the builtins the
/// compile `target` provides.
pub fn inject_if_used(
    program: Program,
    target: crate::codegen_support::platform::Target,
    inventory: &mut crate::optimize::reachability::PreludeInventory,
) -> Result<Program, CompileError> {
    if !crate::closed_world::is_enabled() {
        return Ok(program);
    }
    let mut names = BTreeSet::new();
    // Each literal's occurrences, and those in a position where the string is never a value a call
    // could receive: a probe's argument (`function_exists('clamp')` asks whether the name exists)
    // and an array key (`$frame['file']`, `array_key_exists('file', $frame)` name an element; the
    // key goes nowhere).
    let mut occurrences: crate::fast_hash::FastMap<&str, usize> = crate::fast_hash::FastMap::default();
    let mut inert: crate::fast_hash::FastMap<&str, usize> = crate::fast_hash::FastMap::default();
    walk_nodes(&program, &mut |node| {
        let inert_position = match node {
            Node::Expr(Expr { kind: ExprKind::StringLiteral(value), .. }) => {
                if value.len() <= 64 {
                    names.insert(value.as_str());
                    *occurrences.entry(value.as_str()).or_default() += 1;
                }
                None
            }
            Node::Expr(Expr { kind: ExprKind::FunctionCall { name, args }, .. })
                if matches!(
                    crate::names::php_symbol_key(name.as_str().trim_start_matches('\\')).as_str(),
                    "function_exists" | "is_callable" | "array_key_exists" | "key_exists"
                ) =>
            {
                args.first()
            }
            Node::Expr(Expr { kind: ExprKind::ArrayAccess { index, .. }, .. }) => Some(&**index),
            Node::Stmt(Stmt {
                kind:
                    StmtKind::ArrayAssign { index, .. }
                    | StmtKind::PropertyArrayAssign { index, .. }
                    | StmtKind::StaticPropertyArrayAssign { index, .. }
                    | StmtKind::StaticPropertyElementRefAssign { index, .. },
                ..
            }) => Some(index),
            Node::Stmt(Stmt { kind: StmtKind::DynamicStaticPropertyWrite { index, .. }, .. }) => {
                index.as_ref()
            }
            _ => None,
        };
        if let Some(value) = literal(inert_position) {
            *inert.entry(value).or_default() += 1;
        }
    });
    names.retain(|name| inert.get(name) != occurrences.get(name));
    // Only a builtin the profile shows on this target: `--strict-php` hides the extension builtins, a
    // builtin the target does not provide (`pcntl_getcpu()` on macOS) has no body a wrapper could
    // call, and a function the program declares under one of their names (php refuses to redeclare a
    // visible one) answers that name itself.
    let strict = crate::strict_php::is_enabled();
    // A wrapper calls its builtin directly, and a builtin backed by a compiler prelude lowers to
    // that prelude's helper: a wrapper whose helpers are not declared (the string was only text,
    // `text(...['strrev', 'xml_set_element_handler'])`) would call a function that does not
    // exist, so it is not built. The helpers are declared when the program calls the builtin or
    // names it where a declared `callable` keeps the string.
    let declared_functions: std::collections::HashSet<String> = program
        .iter()
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::FunctionDecl { name, .. } => Some(name.trim_start_matches('\\').to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    let wrappers: Vec<Stmt> = names
        .iter()
        .filter(|name| {
            crate::types::checker::builtins::is_php_visible_builtin_function_for_target(name, strict, target)
        })
        .filter(|name| {
            crate::builtins::registry::callable_wrapper_prelude_helpers(name).iter().all(|helper| {
                declared_functions.contains(&helper.to_ascii_lowercase())
            })
        })
        .filter_map(|name| wrapper_of(name))
        .collect();
    if wrappers.is_empty() {
        return Ok(program);
    }
    let mut combined = crate::name_resolver::resolve(wrappers)?;
    inventory.record_program(GROUP, &combined);
    combined.extend(program);
    Ok(combined)
}

/// The string a position holds when it is a literal.
fn literal(position: Option<&Expr>) -> Option<&str> {
    match position {
        Some(Expr { kind: ExprKind::StringLiteral(value), .. }) => Some(value.as_str()),
        _ => None,
    }
}

/// Builds `function __elephc_callable_x($a, $b = 1, ...$rest) { return x($a, $b, ...$rest); }`.
fn wrapper_of(name: &str) -> Option<Stmt> {
    let contract = elephc_builtin_contract::lookup(name)?;
    if crate::codegen_support::callable_dispatch::builtin_may_have_runtime_wrapper(name)
        || LITERAL_ARGUMENT_BUILTINS.contains(&name)
        || CALLER_SCOPE_BUILTINS.contains(&name)
        || contract.name != name
        // A language construct or a dedicated syntax (`buffer_new`, `ptr_get`) is no function a
        // name can call.
        || !matches!(contract.kind, elephc_builtin_contract::BuiltinKind::Function)
        // elephc's own pointer and buffer API wants typed operands (`buffer_free()` a local
        // `buffer<T>` variable), which an untyped wrapper parameter is not: the wrapper failed
        // the checker and stopped every `--web` build that names one in a string, as the opcache
        // status array's `'buffer_free'` key does.
        || matches!(contract.area, elephc_builtin_contract::Area::Pointers)
        || contract.internal
        || contract.params.iter().any(|param| param.by_ref)
        || contract.variadic.is_some_and(|variadic| {
            !matches!(variadic.passing, elephc_builtin_contract::PassingMode::Value)
        })
    {
        return None;
    }
    let span = Span::dummy();
    let variable = |param: &str| Expr::new(ExprKind::Variable(param.to_string()), span);
    let mut params = Vec::with_capacity(contract.params.len());
    let mut args = Vec::with_capacity(contract.params.len() + 1);
    for param in contract.params {
        let default = match &param.default {
            Some(default) => Some(default_expr(default)?),
            None => None,
        };
        params.push((param.name.to_string(), None, default, false));
        args.push(variable(param.name));
    }
    let variadic = contract.variadic.map(|variadic| variadic.name.to_string());
    // The body of a variadic wrapper that dispatches on the number of rest arguments.
    let mut dispatch: Option<Vec<Stmt>> = None;
    if let Some(rest) = &variadic {
        // A spread into a builtin is not lowered. `min` and `max` have an array form that means
        // the same; any other variadic builtin is called with each possible number of rest
        // arguments, spelled out, so the builtin keeps its own variadic lowering.
        if !matches!(name, "min" | "max") {
            dispatch = Some(count_dispatch_body(name, &args, rest, span));
        }
    }
    if let (Some(rest), None) = (&variadic, &dispatch) {
        let first = args.pop()?;
        let call = |target: &str, args: Vec<Expr>| {
            Expr::new(ExprKind::FunctionCall { name: global_name(target), args }, span)
        };
        let all = call(
            "array_merge",
            vec![Expr::new(ExprKind::ArrayLiteral(vec![first.clone()]), span), variable(rest)],
        );
        let no_rest = Expr::new(
            ExprKind::BinaryOp {
                left: Box::new(call("count", vec![variable(rest)])),
                op: crate::parser::ast::BinOp::StrictEq,
                right: Box::new(Expr::new(ExprKind::IntLiteral(0), span)),
            },
            span,
        );
        args.push(Expr::new(
            ExprKind::Ternary {
                condition: Box::new(no_rest),
                then_expr: Box::new(first),
                else_expr: Box::new(all),
            },
            span,
        ));
    }
    let dispatching = dispatch.is_some();
    let body = match dispatch {
        Some(body) => body,
        None => {
            let call = Expr::new(
                ExprKind::FunctionCall { name: global_name(name), args },
                span,
            );
            vec![Stmt::new(StmtKind::Return(Some(call)), span)]
        }
    };
    Some(Stmt::new(
        StmtKind::FunctionDecl {
            type_params: Vec::new(),
            name: format!("{WRAPPER_PREFIX}{name}"),
            params,
            param_attributes: Vec::new(),
            variadic,
            variadic_by_ref: false,
            // An untyped variadic reads as a list of unknown elements to the builtins' checks;
            // `mixed` keeps each one a gradual operand.
            variadic_type: if dispatching { Some(crate::synthetic_class::t_mixed()) } else { None },
            return_type: None,
            by_ref_return: false,
            body,
        },
        span,
    ))
}

/// Variadic array builtins whose native form takes exactly two operands and whose n-ary form php
/// defines as that two-operand step applied left to right.
const FOLDED_ARRAY_BUILTINS: &[&str] = &[
    "array_diff",
    "array_diff_key",
    "array_diff_assoc",
    "array_intersect_key",
    "array_intersect_assoc",
];

/// The most rest arguments a dispatching variadic wrapper forwards.
const MAX_FORWARDED_REST: usize = 8;

/// Builds `if (count($rest) === k) { return f(<fixed>, $rest[0], .., $rest[k - 1]); }` for every
/// `k` up to `MAX_FORWARDED_REST`, then an `ArgumentCountError` for more.
fn count_dispatch_body(name: &str, fixed: &[Expr], rest: &str, span: Span) -> Vec<Stmt> {
    use crate::synthetic_class::{e_new_fq, e_str, s_if, s_return, s_throw};
    let variable = |param: &str| Expr::new(ExprKind::Variable(param.to_string()), span);
    // A spread whose length is only known at run time has a helper of its own for these.
    if crate::array_gradual_prelude::spread_helper(name).is_some() {
        let mut args = fixed.to_vec();
        args.push(Expr::new(ExprKind::Spread(Box::new(variable(rest))), span));
        let call = Expr::new(ExprKind::FunctionCall { name: global_name(name), args }, span);
        return vec![s_return(call)];
    }
    // The two-operand array builtins combine left to right, one operand at a time, which is
    // what php defines for any number of them.
    if FOLDED_ARRAY_BUILTINS.contains(&name) && fixed.len() == 1 {
        use crate::synthetic_class::{e_call, e_var, s_assign, s_foreach};
        return vec![
            s_assign("__elephc_acc", fixed[0].clone()),
            s_foreach(
                e_var(rest),
                None,
                "__elephc_next",
                vec![s_assign("__elephc_acc", e_call(name, vec![e_var("__elephc_acc"), e_var("__elephc_next")]))],
            ),
            s_return(e_var("__elephc_acc")),
        ];
    }
    let mut body = Vec::with_capacity(MAX_FORWARDED_REST + 2);
    for count in 0..=MAX_FORWARDED_REST {
        let mut args = fixed.to_vec();
        for index in 0..count {
            args.push(Expr::new(
                ExprKind::ArrayAccess {
                    array: Box::new(variable(rest)),
                    index: Box::new(Expr::new(ExprKind::IntLiteral(index as i64), span)),
                },
                span,
            ));
        }
        let condition = Expr::new(
            ExprKind::BinaryOp {
                left: Box::new(Expr::new(
                    ExprKind::FunctionCall { name: global_name("count"), args: vec![variable(rest)] },
                    span,
                )),
                op: crate::parser::ast::BinOp::StrictEq,
                right: Box::new(Expr::new(ExprKind::IntLiteral(count as i64), span)),
            },
            span,
        );
        let call = Expr::new(ExprKind::FunctionCall { name: global_name(name), args }, span);
        body.push(s_if(condition, vec![s_return(call)], vec![], None));
    }
    body.push(s_throw(e_new_fq(
        "ArgumentCountError",
        vec![e_str(&format!("{name}() called through a callable with too many arguments"))],
    )));
    body
}

/// The fully qualified name of a global function.
fn global_name(name: &str) -> Name {
    Name::from_parts(crate::names::NameKind::FullyQualified, vec![name.to_string()])
}

/// The expression of a contract default, for the forms a literal or constant can spell.
fn default_expr(default: &DefaultSpec) -> Option<Expr> {
    let kind = match default {
        DefaultSpec::Null => ExprKind::Null,
        DefaultSpec::Int(value) => ExprKind::IntLiteral(*value),
        DefaultSpec::Bool(value) => ExprKind::BoolLiteral(*value),
        DefaultSpec::Float(value) => ExprKind::FloatLiteral(*value),
        DefaultSpec::Str(value) => ExprKind::StringLiteral((*value).to_string()),
        DefaultSpec::EmptyArray => ExprKind::ArrayLiteral(Vec::new()),
        DefaultSpec::IntMax => ExprKind::ConstRef(Name::unqualified("PHP_INT_MAX")),
        DefaultSpec::Constant(name) => ExprKind::ConstRef(Name::unqualified(*name)),
        _ => return None,
    };
    Some(Expr::new(kind, Span::dummy()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// elephc's pointer and buffer builtins keep no callable wrapper: an untyped parameter
    /// cannot carry the `buffer<T>` or pointer operand their checker demands. An ordinary
    /// builtin still gets one.
    #[test]
    fn pointer_and_buffer_builtins_keep_no_wrapper() {
        for name in ["buffer_free", "buffer_len", "buffer_ptr"] {
            assert!(wrapper_of(name).is_none(), "{name} must keep no wrapper");
        }
        assert!(["ucfirst", "str_pad", "lcfirst", "nl2br", "abs", "hypot"].iter().any(|name| wrapper_of(name).is_some()));
    }
}
