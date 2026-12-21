//! Purpose:
//! Makes an application worker undo the `ini_set()` / `ini_restore()` calls of a request before
//! the next one, so each request starts from the values the bootstrap left (a fresh php-fpm
//! worker restores the ini entries of every request the same way).
//!
//! Called from:
//! - `super::inject_on_compiler_stack()` on the request declarations, only when the program
//!   references `ini_set`, `ini_alter` or `ini_restore` (or calls functions dynamically).
//!
//! Key details:
//! - The web prelude's `ini_set` / `ini_restore` are renamed to `__elephc_web_ini_set_inner` /
//!   `__elephc_web_ini_restore_inner` and re-declared as thin wrappers: outside the bootstrap
//!   phase they journal the entry's value from before its FIRST change of the request.
//! - `__elephc_web_prepare_request` starts with `__elephc_web_ini_journal('', '')`, which replays
//!   the journal through the inner setter (never the wrappers, so nothing is journalled twice)
//!   and empties it. An unchanged request costs one call and one `count` test.
//! - Everything is built as AST; the journal is a function-static array, so it is per worker.

use crate::parser::ast::{BinOp, Stmt, StmtKind, TypeExpr};
use crate::synthetic_class::{
    e_binop, e_bool, e_call, e_int, e_not, e_str, e_var, function, s_array_assign, s_assign,
    s_expr, s_foreach, s_if, s_return, s_return_void, s_static,
};

/// Journal function: records `(option, previous)` once, or replays and empties the journal.
pub(super) const JOURNAL: &str = "__elephc_web_ini_journal";
/// Renamed web `ini_set`.
const SET_INNER: &str = "__elephc_web_ini_set_inner";
/// Renamed web `ini_restore`.
const RESTORE_INNER: &str = "__elephc_web_ini_restore_inner";

/// Rewrites the web `ini_set` / `ini_restore` declarations into journalling wrappers around
/// renamed inner functions and appends the journal. Returns the declarations unchanged when
/// neither is present.
pub(super) fn rewrite(declarations: Vec<Stmt>) -> Vec<Stmt> {
    let mut out = Vec::with_capacity(declarations.len() + 4);
    let mut found = false;
    for mut stmt in declarations {
        let wrapper = match &mut stmt.kind {
            StmtKind::FunctionDecl { name, params, return_type, .. } if name.eq_ignore_ascii_case("ini_set") => {
                found = true;
                let wrapper = wrapper_set(params.clone(), return_type.clone());
                *name = SET_INNER.to_string();
                Some(wrapper)
            }
            StmtKind::FunctionDecl { name, params, return_type, .. } if name.eq_ignore_ascii_case("ini_restore") => {
                found = true;
                let wrapper = wrapper_restore(params.clone(), return_type.clone());
                *name = RESTORE_INNER.to_string();
                Some(wrapper)
            }
            _ => None,
        };
        out.push(stmt);
        out.extend(wrapper);
    }
    if found {
        out.push(journal_function());
    }
    out
}

/// Whether `rewrite` produced the journal (so `__elephc_web_prepare_request` may call the unwind).
pub(super) fn is_present(declarations: &[Stmt]) -> bool {
    declarations.iter().any(|stmt| matches!(&stmt.kind, StmtKind::FunctionDecl { name, .. } if name == JOURNAL))
}

/// Rebuilds a wrapper signature identical to the declaration it wraps.
fn signature(
    name: &str,
    params: Vec<(String, Option<TypeExpr>, Option<crate::parser::ast::Expr>, bool)>,
    return_type: Option<TypeExpr>,
) -> crate::synthetic_class::FunctionBuilder {
    let mut builder = function(name);
    for (param, ty, _, _) in params {
        builder = builder.param(&param, ty.expect("ini wrapper parameters are typed"));
    }
    if let Some(ty) = return_type {
        builder = builder.returns(ty);
    }
    builder
}

/// True while no bootstrap is running, i.e. a request (or the shutdown) is the caller.
fn after_bootstrap() -> crate::parser::ast::Expr {
    e_binop(e_call("elephc_web_application_phase", vec![]), BinOp::StrictNotEq, e_int(0))
}

/// `ini_set()`: the inner setter, then the journal entry for a request-time change.
fn wrapper_set(
    params: Vec<(String, Option<TypeExpr>, Option<crate::parser::ast::Expr>, bool)>,
    return_type: Option<TypeExpr>,
) -> Stmt {
    signature("ini_set", params, return_type)
        .body(vec![
            s_assign("result", e_call(SET_INNER, vec![e_var("option"), e_var("value")])),
            s_if(
                e_binop(after_bootstrap(), BinOp::And, e_binop(e_var("result"), BinOp::StrictNotEq, e_bool(false))),
                vec![s_expr(e_call(JOURNAL, vec![e_var("option"), e_var("result")]))],
                vec![],
                None,
            ),
            s_return(e_var("result")),
        ])
        .build()
}

/// `ini_restore()`: journals the live value first, then runs the inner restore.
fn wrapper_restore(
    params: Vec<(String, Option<TypeExpr>, Option<crate::parser::ast::Expr>, bool)>,
    return_type: Option<TypeExpr>,
) -> Stmt {
    signature("ini_restore", params, return_type)
        .body(vec![
            s_if(
                after_bootstrap(),
                vec![
                    s_assign("previous", e_call("ini_get", vec![e_var("option")])),
                    s_if(
                        e_binop(e_var("previous"), BinOp::StrictNotEq, e_bool(false)),
                        vec![s_expr(e_call(JOURNAL, vec![e_var("option"), e_var("previous")]))],
                        vec![],
                        None,
                    ),
                ],
                vec![],
                None,
            ),
            s_expr(e_call(RESTORE_INNER, vec![e_var("option")])),
            s_return_void(),
        ])
        .build()
}

/// `__elephc_web_ini_journal(string $option, string $previous): void`: with an option, keeps the
/// value from before its first change of this request; with `''`, puts every journalled option
/// back through the inner setter and empties the journal.
fn journal_function() -> Stmt {
    // Seeded with one inert entry: an empty literal has no key type for the checker to infer.
    let empty = || crate::synthetic_class::e_array_assoc(vec![(e_str(""), e_str(""))]);
    function(JOURNAL)
        .param("option", TypeExpr::Str)
        .param("previous", TypeExpr::Str)
        .returns(TypeExpr::Void)
        .body(vec![
            s_static("journal", empty()),
            s_if(
                e_binop(e_var("option"), BinOp::StrictEq, e_str("")),
                vec![
                    s_if(
                        e_binop(e_call("count", vec![e_var("journal")]), BinOp::StrictEq, e_int(1)),
                        vec![s_return_void()],
                        vec![],
                        None,
                    ),
                    s_assign("pending", e_var("journal")),
                    s_assign("journal", empty()),
                    s_foreach(
                        e_var("pending"),
                        Some("name"),
                        "value",
                        vec![s_if(
                            e_binop(e_var("name"), BinOp::StrictNotEq, e_str("")),
                            vec![s_expr(e_call(SET_INNER, vec![e_var("name"), e_var("value")]))],
                            vec![],
                            None,
                        )],
                    ),
                    s_return_void(),
                ],
                vec![],
                None,
            ),
            s_if(
                e_not(e_call("array_key_exists", vec![e_var("option"), e_var("journal")])),
                vec![s_array_assign("journal", e_var("option"), e_var("previous"))],
                vec![],
                None,
            ),
        ])
        .build()
}
