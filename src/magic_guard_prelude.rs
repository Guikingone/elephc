//! Purpose:
//! Gives `__get()`, `__isset()` and `__unset()` php's recursion guard: while one of them runs for
//! an object and a name, the same access from inside it is an ordinary access to a property that
//! is not there.
//!
//! Called from:
//! - `crate::backend_gap_prelude::inject_if_used`, which guards every such method of the program.
//!
//! Key details:
//! - The guard is in the method, not at the accesses that call it: every route to the method
//!   (static name, computed name, boxed receiver, interpreter) then obeys it. The body becomes
//!   `if (($entry = enter($key)) === 0) { return refused(...); } try { <body> } catch (Throwable $t) { <a quiet entry becomes a plain one> throw $t; }
//!   finally { leave($entry, $key); }`.
//! - php does not guard an explicit call (`$o->__get('n')`, `parent::__get($n)`): such a call
//!   announces itself with [`DIRECT`], which the next [`ENTER`] consumes.
//! - A refused method hides its frame, because php never calls it: the warning and the Error are
//!   those of the access, and the first frame left is the code that made it. Its class decides
//!   between php's `Cannot access private property` and `Undefined property`.
//! - A `__get()` that declares a type without null cannot answer the null of a refused read: it
//!   raises the TypeError that php raises when such a method returns that null.
//! - `__set()` has its guard at the write (`__rt_magic_set_guard_push`), where the ordinary write
//!   that php falls back to is lowered.
//! - The helpers are BUILT, never parsed: elephc does not parse PHP source outside tests.

use crate::codegen_support::runtime::LazyOp;
use crate::names::generated_local_name;
use crate::parser::ast::visit::{walk_nodes_mut, NodeMut};
use crate::parser::ast::{BinOp, ClassMethod, Expr, ExprKind, Program, Stmt, StmtKind, TypeExpr};
use crate::synthetic_class::{
    class, e_array, e_binop, e_bool, e_call, e_concat_all, e_index, e_int, e_new_fq, e_null,
    e_null_coalesce, e_static_prop, e_str, e_ternary, e_this, e_var, function,
    php_semantics_declarations, s_assign, s_expr, s_for, s_if, s_return, s_return_void,
    s_static_prop_array_assign, s_static_prop_assign, s_throw, s_try, t_array, t_mixed,
};

/// Marks the next guarded entry as an explicit call: `(mixed $name): mixed`, answering `$name`.
const DIRECT: &str = "__elephc_magic_direct";
/// Enters a magic method: `(string $key): int`, one of the entries below.
const ENTER: &str = "__elephc_magic_enter";
/// Leaves it: `(int $entry, string $key): void`.
const LEAVE: &str = "__elephc_magic_leave";
/// Answers a refused access: `(int $kind, mixed $object, string $name): mixed`.
const REFUSED: &str = "__elephc_magic_refused";
/// Holds the keys of the guarded methods that run.
pub(crate) const STATE: &str = "__ElephcMagicGuards";
/// Static flag of [`STATE`]: the access being evaluated is an `isset()`, `empty()` or `??` operand,
/// so a refused read answers null without a diagnostic, as php's `BP_VAR_IS` fetch does.
pub(crate) const QUIET: &str = "quiet";

/// php would not call the method.
const ENTRY_REFUSED: i64 = 0;
/// The method runs and its key is taken.
const ENTRY_GUARDED: i64 = 1;
/// An explicit call, which php does not guard.
const ENTRY_DIRECT: i64 = 2;
/// Added to the two entries above when the call came from a quiet fetch. The body of the method is
/// not part of that fetch: the mode is off while it runs and comes back when it leaves.
const ENTRY_FROM_QUIET: i64 = 2;

/// The methods that take the guard, with the number that names the kind of access.
const GUARDED: [(&str, i64); 3] = [("__get", READ), ("__isset", ISSET), ("__unset", UNSET)];
const READ: i64 = 1;
const ISSET: i64 = 3;
const UNSET: i64 = 4;

/// Whether `function` asks for a backtrace on the compiler's behalf: its request says nothing about
/// the program, whose methods stay inlinable.
pub(crate) fn asks_own_backtrace(function: &str) -> bool {
    function == REFUSED
}

/// Whether a trace must not name this function: php refuses the access without a call.
pub(crate) fn is_invisible(function: &str) -> bool {
    [DIRECT, ENTER, LEAVE, REFUSED].contains(&function)
}

/// Guards every magic accessor of `program` and marks its explicit calls. Answers whether there
/// was one, in which case the program needs [`declarations`].
pub(crate) fn guard_accessors(program: &mut Program) -> bool {
    let mut guarded = false;
    walk_nodes_mut(program, &mut |node| {
        if let NodeMut::Stmt(stmt) = node {
            if let StmtKind::ClassDecl { methods, .. }
            | StmtKind::TraitDecl { methods, .. }
            | StmtKind::EnumDecl { methods, .. } = &mut stmt.kind
            {
                for method in methods {
                    guarded |= guard_method(method);
                }
            }
        }
    });
    if guarded {
        walk_nodes_mut(program, &mut |node| {
            if let NodeMut::Expr(expr) = node {
                mark_explicit_call(expr);
            }
        });
    }
    guarded
}

/// Wraps the body of `method` when it is a magic accessor; see the module preamble.
fn guard_method(method: &mut ClassMethod) -> bool {
    let Some((_, kind)) = GUARDED.iter().find(|(name, _)| method.name.eq_ignore_ascii_case(name)) else {
        return false;
    };
    let [(name, _, _, false)] = method.params.as_slice() else {
        return false;
    };
    // A generator's body does not run during the call, which is all php guards.
    if !method.has_body || method.is_static || crate::types::checker::yield_validation::body_contains_yield(&method.body) {
        return false;
    }
    let name = name.clone();
    let key = generated_local_name("__elephc_magic_key");
    let entry = generated_local_name("__elephc_magic_entry");
    let answer = generated_local_name("__elephc_magic_answer");
    let thrown = generated_local_name("__elephc_magic_thrown");
    let refused = e_call(REFUSED, vec![e_int(*kind), e_this(), e_var(&name)]);
    let refusal = match *kind {
        // A method that returns by reference needs a variable to return.
        READ => vec![s_assign(&answer, refused), s_return(e_var(&answer))],
        ISSET => vec![s_return(e_bool(false))],
        _ => vec![s_expr(refused), s_return_void()],
    };
    let mut hidden = vec![s_expr(e_call(
        crate::lazy_object_prelude::OP,
        vec![e_this(), e_null(), e_int(LazyOp::HideFrame as i64), e_int(0)],
    ))];
    hidden.extend(refusal);
    let body = std::mem::take(&mut method.body);
    method.body = vec![
        s_assign(
            &key,
            e_concat_all(vec![
                e_str(&format!("{kind}:")),
                e_call("spl_object_id", vec![e_this()]),
                e_str(":"),
                e_var(&name),
            ]),
        ),
        s_assign(&entry, e_call(ENTER, vec![e_var(&key)])),
        s_if(e_binop(e_var(&entry), BinOp::StrictEq, e_int(ENTRY_REFUSED)), hidden, vec![], None),
        s_try(
            body,
            // The fetch that called a method that throws is abandoned, and its silence with it.
            vec![(
                vec!["Throwable"],
                Some(thrown.as_str()),
                vec![
                    s_if(
                        e_binop(e_var(&entry), BinOp::Gt, e_int(ENTRY_FROM_QUIET)),
                        vec![s_assign(&entry, e_binop(e_var(&entry), BinOp::Sub, e_int(ENTRY_FROM_QUIET)))],
                        vec![],
                        None,
                    ),
                    s_throw(e_var(&thrown)),
                ],
            )],
            Some(vec![s_expr(e_call(LEAVE, vec![e_var(&entry), e_var(&key)]))]),
        ),
    ];
    true
}

/// Turns `$o->__get(<name>)` and `parent::__get(<name>)` into a call that announces itself.
fn mark_explicit_call(expr: &mut Expr) {
    let (ExprKind::MethodCall { method, args, .. }
    | ExprKind::NullsafeMethodCall { method, args, .. }
    | ExprKind::StaticMethodCall { method, args, .. }) = &mut expr.kind
    else {
        return;
    };
    if !GUARDED.iter().any(|(name, _)| method.eq_ignore_ascii_case(name)) {
        return;
    }
    if let [name] = args.as_mut_slice() {
        if !matches!(name.kind, ExprKind::Spread(_) | ExprKind::NamedArg { .. }) {
            let span = name.span;
            let argument = std::mem::replace(name, e_null());
            *name = e_call(DIRECT, vec![argument]);
            name.span = span;
        }
    }
}

/// `__ElephcMagicGuards::$running[$key]`.
fn running() -> Expr {
    e_index(e_static_prop(STATE, "running"), e_var("key"))
}

/// `if (<condition>) { return <value>; }`.
fn return_if(condition: Expr, value: Expr) -> Stmt {
    s_if(condition, vec![s_return(value)], vec![], None)
}

/// Returns the helper declarations for injection.
pub(crate) fn declarations() -> Program {
    php_semantics_declarations(|| {
        vec![
            class(STATE)
                .final_()
                .static_prop("running", t_array(), Some(e_array(vec![])))
                .static_prop("direct", TypeExpr::Bool, Some(e_bool(false)))
                .static_prop(QUIET, TypeExpr::Bool, Some(e_bool(false)))
                .build(),
            function(DIRECT)
                .param("name", t_mixed())
                .returns(t_mixed())
                .body(vec![s_static_prop_assign(STATE, "direct", e_bool(true)), s_return(e_var("name"))])
                .build(),
            enter(),
            function(LEAVE)
                .param("entry", TypeExpr::Int)
                .param("key", TypeExpr::Str)
                .returns(TypeExpr::Void)
                .body(vec![
                    // Written even when the mode was off: a throw may have left it on.
                    s_static_prop_assign(
                        STATE,
                        QUIET,
                        e_binop(e_var("entry"), BinOp::Gt, e_int(ENTRY_FROM_QUIET)),
                    ),
                    s_if(
                        e_binop(
                            e_binop(e_var("entry"), BinOp::StrictEq, e_int(ENTRY_GUARDED)),
                            BinOp::Or,
                            e_binop(
                                e_var("entry"),
                                BinOp::StrictEq,
                                e_int(ENTRY_GUARDED + ENTRY_FROM_QUIET),
                            ),
                        ),
                        vec![s_expr(e_call("unset", vec![running()]))],
                        vec![],
                        None,
                    ),
                ])
                .build(),
            refused(),
        ]
    })
}

/// Builds [`ENTER`].
fn enter() -> Stmt {
    let entered = |entry: i64| {
        vec![
            s_if(
                e_static_prop(STATE, QUIET),
                vec![
                    s_static_prop_assign(STATE, QUIET, e_bool(false)),
                    s_return(e_int(entry + ENTRY_FROM_QUIET)),
                ],
                vec![],
                None,
            ),
            s_return(e_int(entry)),
        ]
    };
    let mut direct = vec![s_static_prop_assign(STATE, "direct", e_bool(false))];
    direct.extend(entered(ENTRY_DIRECT));
    let mut body = vec![
        s_if(e_static_prop(STATE, "direct"), direct, vec![], None),
        return_if(e_call("isset", vec![running()]), e_int(ENTRY_REFUSED)),
        s_static_prop_array_assign(STATE, "running", e_var("key"), e_bool(true)),
    ];
    body.extend(entered(ENTRY_GUARDED));
    function(ENTER).param("key", TypeExpr::Str).returns(TypeExpr::Int).body(body).build()
}

/// Builds [`REFUSED`]: what php answers when the access goes to the property itself.
fn refused() -> Stmt {
    use crate::lazy_object_prelude::{KEY, OP};
    let row_op = |op: LazyOp, index: Expr| e_call(OP, vec![e_var("object"), e_null(), e_int(op as i64), index]);
    let error = |message: Vec<Expr>| s_throw(e_new_fq("Error", vec![e_concat_all(message)]));
    let named = || e_concat_all(vec![e_var("label"), e_str("::$"), e_var("name")]);
    let slot_is = |mangled: Expr| e_binop(e_var("slot"), BinOp::StrictEq, mangled);
    // A private property is the scope's own, or the object's, which the scope cannot reach; one
    // that an ancestor keeps for itself is not there at all.
    let own = || slot_is(e_concat_all(vec![e_str("\0"), e_var("scope"), e_str("\0"), e_var("name")]));
    let private = || slot_is(e_concat_all(vec![
        e_str("\0"), e_call("get_class", vec![e_var("object")]), e_str("\0"), e_var("name"),
    ]));
    let protected = || slot_is(e_concat_all(vec![e_str("\0*\0"), e_var("name")]));
    let public = || slot_is(e_var("name"));
    let found = e_binop(e_binop(own(), BinOp::Or, public()), BinOp::Or, protected());
    let mut answer = vec![];
    answer.push(s_if(
        e_binop(e_var("kind"), BinOp::StrictEq, e_int(UNSET)),
        vec![s_return(e_null())],
        vec![],
        None,
    ));
    answer.push(s_if(
        e_binop(
            e_binop(e_var("declared"), BinOp::GtEq, e_int(0)),
            BinOp::And,
            e_binop(row_op(LazyOp::SlotIsTyped, e_var("declared")), BinOp::StrictEq, e_int(1)),
        ),
        vec![error(vec![
            e_str("Typed property "),
            named(),
            e_str(" must not be accessed before initialization"),
        ])],
        vec![],
        None,
    ));
    answer.push(s_expr(e_call(
        "__elephc_builtin_warning",
        vec![e_concat_all(vec![e_str("Undefined property: "), named()])],
    )));
    answer.push(s_return(e_null()));
    let mut body = vec![
        return_if(e_static_prop(STATE, QUIET), e_null()),
        s_assign("label", e_call("get_class", vec![e_var("object")])),
        // php prints an anonymous class by its parent, up to the NUL that ends the readable part.
        s_if(
            e_binop(e_call("strpos", vec![e_var("label"), e_str("class@anonymous")]), BinOp::StrictNotEq, e_bool(false)),
            vec![
                s_assign("parent", e_call("get_parent_class", vec![e_var("object")])),
                s_assign("label", e_concat_all(vec![
                    e_ternary(e_binop(e_var("parent"), BinOp::StrictEq, e_bool(false)), e_str("class"), e_var("parent")),
                    e_str("@anonymous"),
                ])),
            ],
            vec![],
            None,
        ),
        // DEBUG_BACKTRACE_IGNORE_ARGS, and only the frame that made the access.
        s_assign("frames", e_call("debug_backtrace", vec![e_int(2), e_int(1)])),
        s_assign("scope", e_null_coalesce(
            e_index(e_index(e_var("frames"), e_int(0)), e_str("class")),
            e_str(""),
        )),
        s_assign("declared", e_int(-1)),
        s_assign("hidden", e_bool(false)),
        s_assign("rows", row_op(LazyOp::RowCount, e_int(0))),
        s_for(
            Some(s_assign("row", e_int(0))),
            Some(e_binop(e_var("row"), BinOp::Lt, e_var("rows"))),
            Some(s_expr(crate::synthetic_class::e_post_inc("row"))),
            vec![
                s_assign("slot", e_call(KEY, vec![e_var("object"), e_var("row")])),
                s_if(
                    found,
                    vec![s_assign("declared", row_op(LazyOp::RowSlot, e_var("row")))],
                    vec![(private(), vec![s_assign("hidden", e_bool(true))])],
                    None,
                ),
            ],
        ),
        s_if(
            e_binop(e_var("hidden"), BinOp::And, e_binop(e_var("declared"), BinOp::Lt, e_int(0))),
            vec![error(vec![e_str("Cannot access private property "), named()])],
            vec![],
            None,
        ),
    ];
    body.extend(answer);
    function(REFUSED)
        .param("kind", TypeExpr::Int)
        .param("object", t_mixed())
        .param("name", TypeExpr::Str)
        .returns(t_mixed())
        .body(body)
        .build()
}
