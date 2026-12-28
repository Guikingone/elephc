//! Purpose:
//! Gives a build without the interpreter a callable for each builtin a string names when the builtin has no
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
//! - A by-reference parameter stays by reference in the wrapper (`sort(&$array)`), so a name held
//!   in a string writes through the caller's variable like the direct call does.
//! - A builtin with a default no literal can spell, or a by-reference variadic, keeps no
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

/// Builtins that read their CALLER's frame or class scope. A wrapper has a frame and scope of its
/// own, so its answer would be the wrapper's: `get_called_class` even fails the checker there,
/// since the wrapper sits outside any class -- a bare `'get_called_class'` string in a program
/// (psysh's `CalledClassPass` lists it) stopped the whole build.
const CALLER_SCOPE_BUILTINS: [&str; 7] = [
    "get_called_class",
    "func_get_args",
    "func_get_arg",
    "func_num_args",
    "get_defined_vars",
    "compact",
    "extract",
];

/// The caller-scope builtins php itself refuses by name: `Cannot call compact() dynamically`.
/// Their wrapper raises that `Error`, once its own parameters have checked the argument count.
fn forbids_dynamic_call(key: &str) -> bool {
    is_caller_scope_builtin(key) && key != "get_called_class"
}

/// The type a wrapper declares for a parameter whose builtin has no gradual form: the direct call
/// inside would be refused over an untyped operand.
fn declared_param_type(builtin: &str, param: &str) -> Option<crate::parser::ast::TypeExpr> {
    Some(match (builtin, param) {
        ("iterator_apply", "iterator") => crate::synthetic_class::t_class("\\Traversable"),
        ("iterator_apply", "callback") => crate::parser::ast::TypeExpr::Named(Name::unqualified("callable")),
        ("pcntl_setqos_class", "qos_class") => crate::synthetic_class::t_class("\\Pcntl\\QosClass"),
        _ => return None,
    })
}

/// By-reference parameters whose lowering needs a local of the calling function: the wrapper calls
/// the builtin on a local of its own and copies the answer to the caller's variable.
fn writes_through_a_local(builtin: &str, param: &str) -> bool {
    matches!(
        (builtin, param),
        ("mb_ereg" | "mb_eregi", "matches")
            | ("mb_parse_str", "result")
            | ("stream_socket_recvfrom", "address")
    )
}

/// Whether `key` (a lower-cased builtin name) reads its caller's frame or scope, which no wrapper can answer.
pub fn is_caller_scope_builtin(key: &str) -> bool {
    CALLER_SCOPE_BUILTINS.contains(&key)
}

/// The builtin name a compiled function answers for, when it is one of these wrappers.
pub fn builtin_name_of_wrapper(function: &str) -> Option<&str> {
    function.strip_prefix(WRAPPER_PREFIX)
}

/// The name of the prelude function that wraps builtin `key` (a lower-cased builtin name).
pub fn prelude_callable_wrapper_name(key: &str) -> String {
    format!("{WRAPPER_PREFIX}{key}")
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
    if !crate::no_interpreter::is_enabled() {
        return Ok(program);
    }
    let mut names = BTreeSet::new();
    // Each literal's occurrences, and those in a position where the string is never a value a call
    // could receive: a probe's argument (`function_exists('clamp')` asks whether the name exists)
    // and an array key (`$frame['file']`, `array_key_exists('file', $frame)` name an element; the
    // key goes nowhere).
    let mut occurrences: crate::fast_hash::FastMap<&str, usize> = crate::fast_hash::FastMap::default();
    let mut inert: crate::fast_hash::FastMap<&str, usize> = crate::fast_hash::FastMap::default();
    // The fixed ends of every composed string (`"{$kind}_exists"`), and the operands that belong to
    // a longer composition, which alone knows both ends.
    let mut composed: Vec<(*const Expr, &str, &str)> = Vec::new();
    let mut partial: crate::fast_hash::FastSet<*const Expr> = crate::fast_hash::FastSet::default();
    walk_nodes(&program, &mut |node| {
        if let Node::Expr(expr) = node {
            if let ExprKind::BinaryOp { left, op: crate::parser::ast::BinOp::Concat, right } = &expr.kind {
                partial.extend([&**left as *const Expr, &**right as *const Expr]);
                composed.push((expr, fixed_end(left, true), fixed_end(right, false)));
            }
        }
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
    for (expr, start, end) in composed {
        if !partial.contains(&expr) {
            names.extend(builtins_between(start.trim_start_matches('\\'), end));
        }
    }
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
        .filter_map(|name| wrapper_of(name, &declared_functions))
        .collect();
    if wrappers.is_empty() {
        return Ok(program);
    }
    let mut combined = crate::name_resolver::resolve(wrappers)?;
    inventory.record_program(GROUP, &combined);
    combined.extend(program);
    Ok(combined)
}

/// The literal a composed string starts (`first`) or ends with, or an empty string.
fn fixed_end(expr: &Expr, first: bool) -> &str {
    match &expr.kind {
        ExprKind::StringLiteral(value) => value,
        ExprKind::BinaryOp { left, op: crate::parser::ast::BinOp::Concat, right } => {
            fixed_end(if first { left } else { right }, first)
        }
        _ => "",
    }
}

/// The builtins a string composed between two fixed ends can name (`"{$kind}_exists"`).
///
/// Function names are words joined by underscores, so only an end that stops at one counts: a text
/// that merely starts with a letter would otherwise name every builtin that does.
fn builtins_between<'a>(start: &'a str, end: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    let whole_words = (start.len() > 1 && start.ends_with('_')) || (end.len() > 1 && end.starts_with('_'));
    elephc_builtin_contract::contracts().iter().map(|contract| contract.name).filter(move |name| {
        whole_words
            && name.len() > start.len() + end.len()
            && name.starts_with(start)
            && name.ends_with(end)
    })
}

/// The string a position holds when it is a literal.
fn literal(position: Option<&Expr>) -> Option<&str> {
    match position {
        Some(Expr { kind: ExprKind::StringLiteral(value), .. }) => Some(value.as_str()),
        _ => None,
    }
}

/// Builds `function __elephc_callable_x($a, $b = 1, ...$rest) { return x($a, $b, ...$rest); }`.
fn wrapper_of(name: &str, declared: &std::collections::HashSet<String>) -> Option<Stmt> {
    let contract = elephc_builtin_contract::lookup(name)?;
    if (crate::codegen_support::callable_dispatch::builtin_may_have_runtime_wrapper(name)
            && !RUNTIME_WRAPPER_IS_PARTIAL.contains(&name))
        || name == "get_called_class"
        // Its lowering wants arrays of a known element storage, which no wrapper parameter has: a
        // wrapper would stop the build of every program that only holds the name.
        || name == "pcntl_exec"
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
        || (contract.variadic_by_ref && name != "sscanf")
    {
        return None;
    }
    if name == "array_keys" {
        return Some(array_keys_wrapper());
    }
    let span = Span::dummy();
    let variable = |param: &str| Expr::new(ExprKind::Variable(param.to_string()), span);
    // `hash()` / `hash_file()` take `$options` only through their prelude helper: a wrapper over
    // the native builtin would call it with the fourth argument its arity refuses. Name the helper
    // when the program declares it (php accepts `call_user_func('hash', ..., $options)`), else the
    // wrapper keeps the native arity.
    let options_helper = crate::hash_prelude::options_helper(name);
    let callee = options_helper.filter(|helper| declared.contains(*helper)).unwrap_or(name);
    let param_limit = match options_helper {
        Some(_) if callee == name => crate::hash_prelude::HASH_PARAM_COUNT - 1,
        _ => contract.params.len(),
    };
    let mut params = Vec::with_capacity(contract.params.len());
    let mut args = Vec::with_capacity(contract.params.len() + 1);
    for param in &contract.params[..param_limit] {
        let default = match &param.default {
            Some(default) => Some(default_expr(default)?),
            None => None,
        };
        params.push((param.name.to_string(), declared_param_type(name, param.name), default, param.by_ref));
        args.push(if (name, param.name) == ("iterator_apply", "args") {
            // Its lowering walks an array whose storage it knows.
            crate::synthetic_class::e_cast(crate::parser::ast::CastType::Array, variable(param.name))
        } else if name == "stream_socket_accept" && param.name == "timeout" {
            // Its lowering takes a number; a `null` one is the configured default.
            use crate::synthetic_class::{e_call, e_null_coalesce, e_str};
            e_call(
                "floatval",
                vec![e_null_coalesce(
                    variable(param.name),
                    e_call("ini_get", vec![e_str("default_socket_timeout")]),
                )],
            )
        } else if writes_through_a_local(name, param.name) {
            variable("__elephc_written")
        } else {
            variable(param.name)
        });
    }
    let variadic = contract.variadic.map(str::to_string);
    // The body of a variadic wrapper that dispatches on the number of rest arguments.
    let mut dispatch: Option<Vec<Stmt>> = None;
    if let Some(rest) = &variadic {
        // A spread into a builtin is not lowered. `min` and `max` have an array form that means
        // the same; any other variadic builtin is called with each possible number of rest
        // arguments, spelled out, so the builtin keeps its own variadic lowering.
        if name == "sscanf" {
            dispatch = Some(scan_body(&args, rest));
        } else if !matches!(name, "min" | "max") {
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
    let written = contract.params.iter().find(|param| writes_through_a_local(name, param.name));
    let body = match dispatch {
        _ if forbids_dynamic_call(name) => vec![crate::synthetic_class::s_throw(
            crate::synthetic_class::e_new_fq(
                "Error",
                vec![crate::synthetic_class::e_str(&format!("Cannot call {name}() dynamically"))],
            ),
        )],
        // `pow()` is `**`: the direct call is rewritten by the name resolver, which has already run.
        None if name == "pow" => vec![crate::synthetic_class::s_return(
            crate::synthetic_class::e_binop(
                args[0].clone(),
                crate::parser::ast::BinOp::Pow,
                args[1].clone(),
            ),
        )],
        None if written.is_some() => {
            use crate::synthetic_class::{e_null, e_var, s_assign, s_return};
            let call = Expr::new(
                ExprKind::FunctionCall { name: global_name(callee), args },
                Span::synthetic(),
            );
            vec![
                s_assign(
                    "__elephc_written",
                    if name == "stream_socket_recvfrom" { crate::synthetic_class::e_str("") } else { e_null() },
                ),
                s_assign("__elephc_answer", call),
                s_assign(written.map(|param| param.name)?, e_var("__elephc_written")),
                s_return(e_var("__elephc_answer")),
            ]
        }
        Some(body) => body,
        None => {
        // A DISTINCT span, so the checker's answer for this call (filed per span) is the one lowering
        // reads back, as for a call a program wrote; `dummy()` shares one key between every wrapper.
        let call_with = |args: Vec<Expr>| {
            Expr::new(
                ExprKind::FunctionCall { name: global_name(callee), args },
                Span::synthetic(),
            )
        };
        // A trailing optional parameter that defaults to `null` and arrives as `null` was not passed:
        // a builtin such as `strtr()` reads an explicit `null` as a different call shape.
        let mut body = Vec::new();
        if variadic.is_none() {
            let first_optional = (0..param_limit)
                .rev()
                .take_while(|index| matches!(contract.params[*index].default, Some(DefaultSpec::Null)))
                .last();
            if let Some(first) = first_optional {
                for index in first..param_limit {
                    let mut all_null = crate::synthetic_class::e_binop(
                        args[index].clone(),
                        crate::parser::ast::BinOp::StrictEq,
                        crate::synthetic_class::e_null(),
                    );
                    for later in &args[index + 1..] {
                        all_null = crate::synthetic_class::e_binop(
                            all_null,
                            crate::parser::ast::BinOp::And,
                            crate::synthetic_class::e_binop(
                                later.clone(),
                                crate::parser::ast::BinOp::StrictEq,
                                crate::synthetic_class::e_null(),
                            ),
                        );
                    }
                    body.push(crate::synthetic_class::s_if(
                        all_null,
                        vec![Stmt::new(StmtKind::Return(Some(call_with(args[..index].to_vec()))), span)],
                        vec![],
                        None,
                    ));
                }
            }
        }
        body.push(Stmt::new(StmtKind::Return(Some(call_with(args))), span));
            body
        }
    };
    Some(Stmt::new(
        StmtKind::FunctionDecl {
            type_params: Vec::new(),
            name: format!("{WRAPPER_PREFIX}{name}"),
            params,
            param_attributes: Vec::new(),
            variadic,
            variadic_by_ref: contract.variadic_by_ref,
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

/// Builtins whose run-time wrapper takes fewer call shapes than php: `array_keys` without its search
/// arguments, `preg_replace` over strings only, the filesystem functions without their flags and
/// stream context (`Filesystem::copy()` opens its target through `$func(...$args)` with all four
/// `fopen` arguments). The prelude wrapper takes them all.
const RUNTIME_WRAPPER_IS_PARTIAL: &[&str] = &[
    "array_chunk",
    "array_keys",
    "count",
    "file_get_contents",
    "file_put_contents",
    "fopen",
    "mkdir",
    "pow",
    "preg_replace",
    "rename",
    "rmdir",
    "unlink",
];

/// Variadic array builtins whose native form takes exactly two operands and whose n-ary form php
/// defines as that two-operand step applied left to right.
const FOLDED_ARRAY_BUILTINS: &[&str] = &[
    "array_replace",
    "array_replace_recursive",
    "array_diff",
    "array_diff_key",
    "array_diff_assoc",
    "array_intersect_key",
    "array_intersect_assoc",
];

/// The key-aware and user-comparator set operations, whose arrays come first and whose one or two
/// comparators come last, with the number of comparators each takes.
const COMPARATOR_SET_BUILTINS: &[(&str, usize)] = &[
    ("array_diff_ukey", 1),
    ("array_intersect_ukey", 1),
    ("array_diff_uassoc", 1),
    ("array_intersect_uassoc", 1),
    ("array_udiff_assoc", 1),
    ("array_uintersect_assoc", 1),
    ("array_udiff_uassoc", 2),
    ("array_uintersect_uassoc", 2),
];

/// The body of the wrapper of a comparator set operation. Their lowering takes two arrays and the
/// comparators, so with a tail (more arrays, the comparators now at its end) the operation is
/// applied left to right, one further array at a time, under the same comparators.
fn comparator_set_body(name: &str, fixed: &[Expr], rest: &str, comparators: usize) -> Vec<Stmt> {
    use crate::synthetic_class::{
        e_array, e_binop, e_call, e_int, e_var, s_array_push, s_assign, s_foreach, s_if, s_return,
    };
    let mut body = vec![s_if(
        e_binop(
            e_call("count", vec![e_var(rest)]),
            crate::parser::ast::BinOp::StrictEq,
            e_int(0),
        ),
        vec![s_return(e_call(name, fixed.to_vec()))],
        vec![],
        None,
    )];
    body.push(s_assign("__elephc_operands", e_array(fixed[1..].to_vec())));
    body.push(s_foreach(
        e_var(rest),
        None,
        "__elephc_item",
        vec![s_array_push("__elephc_operands", e_var("__elephc_item"))],
    ));
    // Popped from the end: the last comparator first.
    let held: Vec<String> =
        (0..comparators).map(|index| format!("__elephc_cmp{index}")).collect();
    for name in held.iter().rev() {
        body.push(s_assign(name, e_call("array_pop", vec![e_var("__elephc_operands")])));
    }
    let mut step = vec![e_var("__elephc_acc"), e_var("__elephc_next")];
    step.extend(held.iter().map(|name| e_var(name)));
    body.push(s_assign("__elephc_acc", fixed[0].clone()));
    body.push(s_foreach(
        e_var("__elephc_operands"),
        None,
        "__elephc_next",
        vec![s_assign("__elephc_acc", e_call(name, step))],
    ));
    body.push(s_return(e_var("__elephc_acc")));
    body
}

/// The wrapper of `array_keys`, whose second parameter has no default to declare: passing it, `null`
/// included, is what makes the call a search.
fn array_keys_wrapper() -> Stmt {
    use crate::parser::ast::BinOp;
    use crate::synthetic_class::{
        e_binop, e_bool, e_call, e_index, e_int, e_null_coalesce, e_var, function, s_if, s_return,
    };
    let searched = |index: i64| e_index(e_var("search"), e_int(index));
    function(&prelude_callable_wrapper_name("array_keys"))
        .param_untyped("array")
        .variadic("search", Some(crate::synthetic_class::t_mixed()))
        .body(vec![
            s_if(
                e_binop(e_call("count", vec![e_var("search")]), BinOp::StrictEq, e_int(0)),
                vec![s_return(e_call("array_keys", vec![e_var("array")]))],
                vec![],
                None,
            ),
            s_return(e_call(
                "array_keys",
                vec![e_var("array"), searched(0), e_null_coalesce(searched(1), e_bool(false))],
            )),
        ])
        .build()
}

/// The body of the `sscanf` wrapper: the scanned list, or, with output variables, each value
/// written through its reference and the number of values assigned.
fn scan_body(fixed: &[Expr], rest: &str) -> Vec<Stmt> {
    use crate::parser::ast::BinOp;
    use crate::synthetic_class::{
        e_binop, e_call, e_int, e_new_fq, e_null, e_str, e_var, s_array_assign, s_assign, s_foreach, s_if,
        s_return, s_throw,
    };
    let count = |name: &str| e_call("count", vec![e_var(name)]);
    let refuse = |op: BinOp, message: &str| {
        s_if(
            e_binop(count(rest), op, count("__elephc_found")),
            vec![s_throw(e_new_fq("ValueError", vec![e_str(message)]))],
            vec![],
            None,
        )
    };
    vec![
        s_assign("__elephc_found", e_call("sscanf", fixed.to_vec())),
        s_if(
            e_binop(count(rest), BinOp::StrictEq, e_int(0)),
            vec![s_return(e_var("__elephc_found"))],
            vec![],
            None,
        ),
        refuse(BinOp::Lt, "Different numbers of variable names and field specifiers"),
        refuse(BinOp::Gt, "Variable is not assigned by any conversion specifiers"),
        s_assign("__elephc_assigned", e_int(0)),
        s_foreach(
            e_var("__elephc_found"),
            Some("__elephc_slot"),
            "__elephc_value",
            vec![s_if(
                e_binop(e_var("__elephc_value"), BinOp::StrictNotEq, e_null()),
                vec![
                    s_array_assign(rest, e_var("__elephc_slot"), e_var("__elephc_value")),
                    s_assign("__elephc_assigned", e_binop(e_var("__elephc_assigned"), BinOp::Add, e_int(1))),
                ],
                vec![],
                None,
            )],
        ),
        s_return(e_var("__elephc_assigned")),
    ]
}

/// The body of the wrapper of a variadic builtin: the builtin called with the fixed operands and
/// the whole variadic tail, whatever its length.
///
/// A spread of a run-time length lowers through the builtin's own variadic lowering (the four
/// builtins with a gradual spread helper, `sprintf`, `pack`, `call_user_func`, ...); the
/// two-operand array builtins are folded instead.
fn count_dispatch_body(name: &str, fixed: &[Expr], rest: &str, span: Span) -> Vec<Stmt> {
    use crate::synthetic_class::s_return;
    let variable = |param: &str| Expr::new(ExprKind::Variable(param.to_string()), span);
    if let Some((_, comparators)) = COMPARATOR_SET_BUILTINS.iter().find(|(set, _)| *set == name) {
        return comparator_set_body(name, fixed, rest, *comparators);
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
    let mut args = fixed.to_vec();
    args.push(Expr::new(ExprKind::Spread(Box::new(variable(rest))), span));
    let call = Expr::new(ExprKind::FunctionCall { name: global_name(name), args }, span);
    vec![s_return(call)]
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
            assert!(wrapper_of(name, &Default::default()).is_none(), "{name} must keep no wrapper");
        }
        assert!(["ucfirst", "str_pad", "lcfirst", "nl2br", "abs", "hypot"].iter().any(|name| wrapper_of(name, &Default::default()).is_some()));
    }
}
