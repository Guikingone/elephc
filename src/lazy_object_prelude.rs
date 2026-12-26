//! Purpose:
//! Builds the compiled half of php 8.4 lazy ghosts: what an uninitialized object keeps (its
//! initializer, its template, the properties exempted from laziness) and what php does with it on
//! the first access.
//!
//! Called from:
//! - `crate::backend_gap_prelude::inject_if_used`, which declares it when the program names a
//!   method that makes an object lazy.
//! - `__rt_lazy_touch` and `__rt_lazy_forget` (`crate::codegen_support::runtime::objects`), which
//!   call [`TOUCH`] and [`FORGET`] through pointers the user data section fills.
//! - The `ReflectionClass` / `ReflectionProperty` lazy methods, whose bodies are the calls below.
//!
//! Key details:
//! - A lazy object is an ordinary instance whose slots are blank (uninitialized marker) and whose
//!   header carries the lazy bit. Its TEMPLATE is a second instance holding the default values:
//!   initialization exchanges the slots, so no default is ever evaluated or copied twice. The
//!   template has no object handle and no destructor, because php allocates no such object.
//! - A property exempted from laziness (`setRawValueWithoutLazyInitialization()`,
//!   `skipLazyInitialization()`) has already taken its template slot; its index is recorded, and
//!   an access to it initializes nothing. An access is judged by NAME, so a private slot sharing
//!   its name with one that is still lazy initializes early rather than read a blank.
//! - [`TOUCH`] returns the Throwable of a failed initialization instead of throwing it: the runtime
//!   has a borrowed box to release first. The object is lazy again by then, as in php.
//! - A program that never makes an object lazy carries none of this, and its property accesses
//!   test nothing (see `crate::codegen::lower_inst::objects::lazy_gate`).
//! - The helpers are BUILT, never parsed: elephc does not parse PHP source outside tests.

use std::cell::Cell;

use crate::codegen_support::runtime::LazyOp;
use crate::parser::ast::{BinOp, Expr, Program, Stmt, TypeExpr};
use crate::synthetic_class::{
    class, e_array, e_binop, e_bool, e_call, e_cast, e_closure_call, e_concat, e_concat_all, e_index, e_int,
    e_method_call, e_new_fq, e_not, e_null, e_null_coalesce, e_post_inc, e_static_prop, e_str,
    e_ternary, e_var, function, php_semantics_declarations, s_array_assign, s_assign,
    s_expr, s_for, s_foreach, s_if, s_return, s_return_void, s_static_prop_array_assign,
    s_static_prop_assign, s_throw, s_try, t_array, t_class, t_mixed,
};

/// Initializes an object before an access: `(mixed $object, string $name): ?Throwable`, boxed.
pub(crate) const TOUCH: &str = "__elephc_lazy_touch";
/// Drops what is kept for a lazy object that dies uninitialized: `(int $handle): void`.
pub(crate) const FORGET: &str = "__elephc_lazy_forget";
/// Turns a fresh instance into a lazy ghost.
pub(crate) const CREATE: &str = "__elephc_lazy_create";
/// Refuses the classes php cannot make lazy.
pub(crate) const GUARD: &str = "__elephc_lazy_guard";
/// Turns an existing instance into a lazy ghost.
pub(crate) const RESET: &str = "__elephc_lazy_reset";
/// Initializes an object on request, running its initializer or not.
pub(crate) const FORCE: &str = "__elephc_lazy_force";
/// Exempts one property from laziness.
pub(crate) const SKIP: &str = "__elephc_lazy_skip";
/// Answers whether one property of an object is still lazy.
pub(crate) const PROPERTY_IS_LAZY: &str = "__elephc_lazy_property_is_lazy";
/// Suspends initialization of one object during a raw write.
pub(crate) const HOLD: &str = "__elephc_lazy_hold";
/// Answers the initializer of an uninitialized object.
pub(crate) const INITIALIZER: &str = "__elephc_lazy_initializer";
/// The internal builtin over `__rt_lazy_op`.
pub(crate) const OP: &str = "__elephc_lazy_op";
/// The internal builtin over `__rt_lazy_key`.
const KEY: &str = "__elephc_lazy_key";
/// The name a serialization touches an object with; no property can have it.
pub(crate) const SERIALIZE_ACCESS: &str = "\0serialize";

/// Holds the per-object state, keyed by object handle.
const STATE: &str = "__ElephcLazyObjects";
const INITIALIZE: &str = "__elephc_lazy_initialize";
const ARM: &str = "__elephc_lazy_arm";
const ROLL_BACK: &str = "__elephc_lazy_roll_back";
const RUN: &str = "__elephc_lazy_run";
const NAME_IS_SKIPPED: &str = "__elephc_lazy_name_is_skipped";
const SLOT_OF: &str = "__elephc_lazy_slot_of";

/// `ReflectionClass::SKIP_INITIALIZATION_ON_SERIALIZE`.
const SKIP_INITIALIZATION_ON_SERIALIZE: i64 = 8;
/// `ReflectionClass::SKIP_DESTRUCTOR`.
const SKIP_DESTRUCTOR: i64 = 16;

/// The methods that make an object lazy. The others only observe or end the state, which no
/// object has without one of these.
const CREATORS: [&str; 2] = ["newLazyGhost", "resetAsLazyGhost"];

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
}

/// Whether a trace must not name this function: php initializes a lazy object from the access
/// itself, without a call. `FORCE` stands for `ReflectionClass::initializeLazyObject()` instead.
pub(crate) fn is_invisible(function: &str) -> bool {
    [TOUCH, INITIALIZE, RUN].contains(&function)
}

/// Whether the program being compiled on this thread can hold a lazy object. Lowering and codegen
/// ask the module for [`TOUCH`] instead: codegen runs on worker threads.
pub(crate) fn enabled() -> bool {
    ENABLED.with(Cell::get)
}

/// Records the answer of [`enabled`] for the compilation running on this thread.
pub(crate) fn set_enabled(enabled: bool) {
    ENABLED.with(|cell| cell.set(enabled));
}

/// Whether `program` names a method that makes an object lazy, or already carries the helpers.
pub(crate) fn program_makes_lazy_objects(program: &Program) -> bool {
    use crate::parser::ast::visit::{walk_nodes, Node};
    use crate::parser::ast::{ExprKind, StmtKind};
    let mut found = false;
    walk_nodes(program, &mut |node| match node {
        Node::Expr(expr) => match &expr.kind {
            ExprKind::MethodCall { method, .. } | ExprKind::NullsafeMethodCall { method, .. } => {
                found |= CREATORS.iter().any(|name| method.eq_ignore_ascii_case(name));
            }
            // `[$class, 'newLazyGhost']` and `$class->$method()` spell the name as a string.
            ExprKind::StringLiteral(text) => {
                found |= CREATORS.iter().any(|name| text.eq_ignore_ascii_case(name));
            }
            _ => {}
        },
        Node::Stmt(stmt) => {
            if let StmtKind::FunctionDecl { name, .. } = &stmt.kind {
                found |= name == TOUCH;
            }
        }
        #[allow(unreachable_patterns)]
        _ => {}
    });
    found
}

/// `__elephc_lazy_op($object, $template, <op>, $index)`.
fn op(object: Expr, template: Expr, op: LazyOp, index: Expr) -> Expr {
    e_call(OP, vec![object, template, e_int(op as i64), index])
}

/// [`op`] for a primitive of the object alone.
fn object_op(which: LazyOp) -> Expr {
    op(e_var("object"), e_null(), which, e_int(0))
}

/// The recorded state `[initializer, template, options, exempted slots]` of handle `$id`.
fn state() -> Expr {
    e_static_prop(STATE, "objects")
}

/// `for ($slot = 0; $slot < <slots>; $slot++) if (!isset($skipped[$slot])) <each>`.
fn for_each_lazy_slot(each: Expr) -> Stmt {
    s_for(
        Some(s_assign("slot", e_int(0))),
        Some(e_binop(e_var("slot"), BinOp::Lt, e_var("slots"))),
        Some(s_expr(e_post_inc("slot"))),
        vec![s_if(
            e_not(e_call("isset", vec![e_index(e_var("skipped"), e_var("slot"))])),
            vec![s_expr(each)],
            vec![],
            None,
        )],
    )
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
                .static_prop("objects", t_array(), Some(e_array(vec![])))
                .static_prop("checked", t_array(), Some(e_array(vec![])))
                .static_prop("held", TypeExpr::Int, Some(e_int(0)))
                .build(),
            touch(),
            forget(),
            initialize(),
            run(),
            arm(),
            roll_back(),
            name_is_skipped(),
            slot_of(),
            guard(),
            create(),
            reset(),
            force(),
            skip(),
            property_is_lazy(),
            hold(),
            initializer(),
        ]
    })
}

/// Builds [`TOUCH`].
fn touch() -> Stmt {
    function(TOUCH)
        .param("object", t_mixed())
        .param("name", TypeExpr::Str)
        .returns(t_mixed())
        .body(vec![
            s_assign("id", e_call("spl_object_id", vec![e_var("object")])),
            return_if(e_binop(e_static_prop(STATE, "held"), BinOp::StrictEq, e_var("id")), e_null()),
            return_if(e_not(e_call("isset", vec![e_index(state(), e_var("id"))])), e_null()),
            s_assign("entry", e_index(state(), e_var("id"))),
            s_assign("options", e_cast(crate::parser::ast::CastType::Int, e_index(e_var("entry"), e_int(2)))),
            return_if(
                e_binop(
                    e_binop(e_var("name"), BinOp::StrictEq, e_str(SERIALIZE_ACCESS)),
                    BinOp::And,
                    e_binop(
                        e_binop(e_var("options"), BinOp::BitAnd, e_int(SKIP_INITIALIZATION_ON_SERIALIZE)),
                        BinOp::StrictNotEq,
                        e_int(0),
                    ),
                ),
                e_null(),
            ),
            return_if(
                e_binop(
                    e_binop(
                        e_binop(e_var("name"), BinOp::StrictNotEq, e_str("")),
                        BinOp::And,
                        e_binop(e_var("name"), BinOp::StrictNotEq, e_str(SERIALIZE_ACCESS)),
                    ),
                    BinOp::And,
                    e_call(NAME_IS_SKIPPED, vec![e_var("object"), e_var("name"), e_index(e_var("entry"), e_int(3))]),
                ),
                e_null(),
            ),
            s_return(e_call(INITIALIZE, vec![e_var("object"), e_var("id"), e_var("entry"), e_bool(true)])),
        ])
        .build()
}

/// Builds [`FORGET`].
fn forget() -> Stmt {
    function(FORGET)
        .param("id", TypeExpr::Int)
        .returns(TypeExpr::Void)
        .body(vec![s_expr(e_call("unset", vec![e_index(state(), e_var("id"))]))])
        .build()
}

/// Builds the initialization itself: `(mixed $object, int $id, array $entry, bool $run): ?Throwable`.
fn initialize() -> Stmt {
    let take = op(e_var("object"), e_var("template"), LazyOp::SwapSlot, e_var("slot"));
    function(INITIALIZE)
        .param("object", t_mixed())
        .param("id", TypeExpr::Int)
        .param("entry", t_array())
        .param("run", TypeExpr::Bool)
        .returns(t_mixed())
        .body(vec![
            s_assign("template", e_index(e_var("entry"), e_int(1))),
            s_assign("skipped", e_index(e_var("entry"), e_int(3))),
            // Only the exempted properties have a value now: what php keeps if the initializer fails.
            s_assign("kept", e_array(vec![])),
            s_if(
                e_binop(e_var("run"), BinOp::And, e_binop(e_call("count", vec![e_var("skipped")]), BinOp::Gt, e_int(0))),
                vec![s_assign("kept", e_cast(crate::parser::ast::CastType::Array, e_var("object")))],
                vec![],
                None,
            ),
            s_expr(e_call(FORGET, vec![e_var("id")])),
            s_expr(object_op(LazyOp::Unmark)),
            s_assign("slots", object_op(LazyOp::SlotCount)),
            for_each_lazy_slot(take),
            s_expr(op(e_var("object"), e_var("template"), LazyOp::SwapDynamic, e_int(0))),
            return_if(e_not(e_var("run")), e_null()),
            s_try(
                vec![s_expr(e_call(RUN, vec![e_index(e_var("entry"), e_int(0)), e_var("object")]))],
                vec![(
                    vec!["\\Throwable"],
                    Some("error"),
                    vec![
                        s_expr(e_call(ROLL_BACK, vec![e_var("object"), e_var("entry"), e_var("kept")])),
                        s_return(e_var("error")),
                    ],
                )],
                None,
            ),
            s_return(e_null()),
        ])
        .build()
}

/// Builds the initializer call and php's check of what it returned.
fn run() -> Stmt {
    function(RUN)
        .param("initializer", t_class("Closure"))
        .param("object", t_mixed())
        .returns(TypeExpr::Void)
        .body(vec![
            s_assign("result", e_closure_call("initializer", vec![e_var("object")])),
            s_if(
                e_binop(e_var("result"), BinOp::StrictNotEq, e_null()),
                vec![s_throw(e_new_fq(
                    "TypeError",
                    vec![e_str("Lazy object initializer must return NULL or no value")],
                ))],
                vec![],
                None,
            ),
        ])
        .build()
}

/// Builds the step that blanks an object and records its state.
fn arm() -> Stmt {
    function(ARM)
        .param("object", t_mixed())
        .param("template", t_mixed())
        .param("initializer", t_mixed())
        .param("options", TypeExpr::Int)
        .param("skipped", t_array())
        .returns(TypeExpr::Void)
        .body(vec![
            s_expr(op(e_var("template"), e_null(), LazyOp::Hide, e_int(0))),
            s_expr(object_op(LazyOp::Mark)),
            s_static_prop_array_assign(
                STATE,
                "objects",
                e_call("spl_object_id", vec![e_var("object")]),
                e_array(vec![e_var("initializer"), e_var("template"), e_var("options"), e_var("skipped")]),
            ),
        ])
        .build()
}

/// `$slots = ...; blank every slot; drop the dynamic properties` of `$object`.
fn blank_everything() -> Vec<Stmt> {
    vec![
        s_assign("slots", object_op(LazyOp::SlotCount)),
        s_for(
            Some(s_assign("slot", e_int(0))),
            Some(e_binop(e_var("slot"), BinOp::Lt, e_var("slots"))),
            Some(s_expr(e_post_inc("slot"))),
            vec![s_expr(op(e_var("object"), e_null(), LazyOp::BlankSlot, e_var("slot")))],
        ),
        s_expr(object_op(LazyOp::DropDynamic)),
    ]
}

/// `(new \ReflectionClass(get_class($object)))->newInstanceWithoutConstructor()`.
fn new_template() -> Expr {
    e_method_call(
        e_new_fq("ReflectionClass", vec![e_call("get_class", vec![e_var("object")])]),
        "newInstanceWithoutConstructor",
        vec![],
    )
}

/// Builds the return to the lazy state after a failed initializer, `$kept` being the `(array)`
/// view of the exempted properties before it ran.
fn roll_back() -> Stmt {
    let mut body = blank_everything();
    body.push(s_foreach(
        e_var("kept"),
        Some("key"),
        "value",
        vec![
            s_assign("key", e_cast(crate::parser::ast::CastType::String, e_var("key"))),
            s_assign("owner", e_call("get_class", vec![e_var("object")])),
            s_assign("end", e_call("strrpos", vec![e_var("key"), e_str("\0")])),
            s_if(
                e_binop(e_var("end"), BinOp::StrictNotEq, e_bool(false)),
                vec![
                    s_assign("scope", e_call("substr", vec![e_var("key"), e_int(1), e_binop(e_var("end"), BinOp::Sub, e_int(1))])),
                    s_assign("key", e_call("substr", vec![e_var("key"), e_binop(e_var("end"), BinOp::Add, e_int(1))])),
                    s_if(
                        e_binop(e_var("scope"), BinOp::StrictNotEq, e_str("*")),
                        vec![s_assign("owner", e_var("scope"))],
                        vec![],
                        None,
                    ),
                ],
                vec![],
                None,
            ),
            s_expr(e_method_call(
                e_new_fq("ReflectionProperty", vec![e_var("owner"), e_var("key")]),
                "setRawValue",
                vec![e_var("object"), e_var("value")],
            )),
        ],
    ));
    body.push(s_expr(e_call(
        ARM,
        vec![
            e_var("object"),
            new_template(),
            e_index(e_var("entry"), e_int(0)),
            e_cast(crate::parser::ast::CastType::Int, e_index(e_var("entry"), e_int(2))),
            e_index(e_var("entry"), e_int(3)),
        ],
    )));
    function(ROLL_BACK)
        .param("object", t_mixed())
        .param("entry", t_array())
        .param("kept", t_array())
        .returns(TypeExpr::Void)
        .body(body)
        .build()
}

/// `for ($row = 0; $row < <rows>; $row++) { $key = <mangled name>; <body> }`.
fn for_each_row(body: Vec<Stmt>) -> Vec<Stmt> {
    let mut each = vec![s_assign("key", e_call(KEY, vec![e_var("object"), e_var("row")]))];
    each.extend(body);
    vec![
        s_assign("rows", object_op(LazyOp::RowCount)),
        s_for(
            Some(s_assign("row", e_int(0))),
            Some(e_binop(e_var("row"), BinOp::Lt, e_var("rows"))),
            Some(s_expr(e_post_inc("row"))),
            each,
        ),
    ]
}

/// The slot index of row `$row`.
fn row_slot() -> Expr {
    op(e_var("object"), e_null(), LazyOp::RowSlot, e_var("row"))
}

/// Builds the by-name question of [`TOUCH`]: is the slot the access reaches exempted? A name
/// spelled `\0Class\0name` is that class's private slot when the object has it. A bare name is the
/// public or protected slot, and every private slot of that name when there is no such one.
fn name_is_skipped() -> Stmt {
    let is_skipped = || e_call("isset", vec![e_index(e_var("skipped"), row_slot())]);
    let mut body = vec![
        return_if(e_binop(e_call("count", vec![e_var("skipped")]), BinOp::StrictEq, e_int(0)), e_bool(false)),
        s_assign("found", e_bool(false)),
        s_assign("every", e_bool(true)),
        s_assign("suffix", e_concat(e_str("\0"), e_var("name"))),
    ];
    body.extend(for_each_row(vec![
        return_if(
            e_binop(
                e_binop(e_var("key"), BinOp::StrictEq, e_var("name")),
                BinOp::Or,
                e_binop(e_var("key"), BinOp::StrictEq, e_concat(e_str("\0*\0"), e_var("name"))),
            ),
            is_skipped(),
        ),
        s_if(
            e_call("str_ends_with", vec![e_var("key"), e_var("suffix")]),
            vec![
                s_assign("found", e_bool(true)),
                s_if(e_not(is_skipped()), vec![s_assign("every", e_bool(false))], vec![], None),
            ],
            vec![],
            None,
        ),
    ]));
    body.push(return_if(
        e_call("str_starts_with", vec![e_var("name"), e_str("\0")]),
        e_call(
            NAME_IS_SKIPPED,
            vec![
                e_var("object"),
                e_call(
                    "substr",
                    vec![
                        e_var("name"),
                        e_binop(
                            e_cast(crate::parser::ast::CastType::Int, e_call("strrpos", vec![e_var("name"), e_str("\0")])),
                            BinOp::Add,
                            e_int(1),
                        ),
                    ],
                ),
                e_var("skipped"),
            ],
        ),
    ));
    body.push(s_return(e_binop(e_var("found"), BinOp::And, e_var("every"))));
    function(NAME_IS_SKIPPED)
        .param("object", t_mixed())
        .param("name", TypeExpr::Str)
        .param("skipped", t_array())
        .returns(TypeExpr::Bool)
        .body(body)
        .build()
}

/// Builds the slot index of the property `$name` declared by `$class`, -1 when there is none.
fn slot_of() -> Stmt {
    let mut body = vec![s_assign(
        "private",
        e_concat_all(vec![e_str("\0"), e_var("class"), e_str("\0"), e_var("name")]),
    )];
    body.extend(for_each_row(vec![return_if(
        e_binop(
            e_binop(e_var("key"), BinOp::StrictEq, e_var("private")),
            BinOp::Or,
            e_binop(
                e_binop(e_var("key"), BinOp::StrictEq, e_var("name")),
                BinOp::Or,
                e_binop(e_var("key"), BinOp::StrictEq, e_concat(e_str("\0*\0"), e_var("name"))),
            ),
        ),
        row_slot(),
    )]));
    body.push(s_return(e_int(-1)));
    function(SLOT_OF)
        .param("object", t_mixed())
        .param("class", TypeExpr::Str)
        .param("name", TypeExpr::Str)
        .returns(TypeExpr::Int)
        .body(body)
        .build()
}

/// Builds [`GUARD`]: php makes instances of user classes lazy, and of `stdClass`, only.
fn guard() -> Stmt {
    let refuse = |middle: &str, tail: Expr| {
        s_throw(e_new_fq(
            "Error",
            vec![e_concat_all(vec![
                e_str("Cannot make instance of internal class lazy: "),
                e_var("name"),
                e_str(middle),
                tail,
            ])],
        ))
    };
    function(GUARD)
        .param("name", TypeExpr::Str)
        .returns(TypeExpr::Void)
        .body(vec![
            s_if(
                e_call("isset", vec![e_index(e_static_prop(STATE, "checked"), e_var("name"))]),
                vec![s_return_void()],
                vec![],
                None,
            ),
            s_assign("class", e_new_fq("ReflectionClass", vec![e_var("name")])),
            s_if(
                e_binop(
                    e_method_call(e_var("class"), "isInternal", vec![]),
                    BinOp::And,
                    e_binop(e_var("name"), BinOp::StrictNotEq, e_str("stdClass")),
                ),
                vec![refuse(" is internal", e_str(""))],
                vec![],
                None,
            ),
            s_foreach(
                e_call("class_parents", vec![e_var("name")]),
                None,
                "parent",
                vec![s_if(
                    e_binop(
                        e_binop(e_var("parent"), BinOp::StrictNotEq, e_str("stdClass")),
                        BinOp::And,
                        e_method_call(e_new_fq("ReflectionClass", vec![e_var("parent")]), "isInternal", vec![]),
                    ),
                    vec![refuse(" inherits internal class ", e_var("parent"))],
                    vec![],
                    None,
                )],
            ),
            s_static_prop_array_assign(STATE, "checked", e_var("name"), e_bool(true)),
        ])
        .build()
}

/// Builds [`CREATE`]: `(mixed $object, mixed $template, Closure $initializer, int $options): object`,
/// two instances built without their constructor. php returns an object without properties as is.
fn create() -> Stmt {
    let mut body = vec![return_if(
        e_binop(object_op(LazyOp::SlotCount), BinOp::StrictEq, e_int(0)),
        e_var("object"),
    )];
    body.extend(blank_everything());
    body.push(s_expr(e_call(
        ARM,
        vec![e_var("object"), e_var("template"), e_var("initializer"), e_var("options"), e_array(vec![])],
    )));
    body.push(s_return(e_var("object")));
    function(CREATE)
        .param("object", t_mixed())
        .param("template", t_mixed())
        .param("initializer", t_class("Closure"))
        .param("options", TypeExpr::Int)
        .returns(t_mixed())
        .body(body)
        .build()
}

/// Builds [`RESET`]: php destructs the old state, then makes the object lazy in place.
fn reset() -> Stmt {
    let mut body = vec![
        s_expr(e_call(GUARD, vec![e_call("get_class", vec![e_var("object")])])),
        s_if(
            e_binop(object_op(LazyOp::Status), BinOp::StrictEq, e_int(1)),
            vec![s_throw(e_new_fq("ReflectionException", vec![e_str("Object is already lazy")]))],
            vec![],
            None,
        ),
        s_if(
            e_binop(
                e_binop(e_var("options"), BinOp::BitAnd, e_int(SKIP_DESTRUCTOR)),
                BinOp::StrictEq,
                e_int(0),
            ),
            vec![s_expr(object_op(LazyOp::Destruct))],
            vec![],
            None,
        ),
        s_expr(e_call(CREATE, vec![e_var("object"), new_template(), e_var("initializer"), e_var("options")])),
    ];
    body.push(s_return_void());
    function(RESET)
        .param("object", t_mixed())
        .param("initializer", t_class("Closure"))
        .param("options", TypeExpr::Int)
        .returns(TypeExpr::Void)
        .body(body)
        .build()
}

/// Builds [`FORCE`]: `(mixed $object, bool $run): void`, throwing what the initializer raised.
fn force() -> Stmt {
    function(FORCE)
        .param("object", t_mixed())
        .param("run", TypeExpr::Bool)
        .returns(TypeExpr::Void)
        .body(vec![
            s_assign("id", e_call("spl_object_id", vec![e_var("object")])),
            s_if(
                e_not(e_call("isset", vec![e_index(state(), e_var("id"))])),
                vec![s_return_void()],
                vec![],
                None,
            ),
            s_assign("entry", e_index(state(), e_var("id"))),
            s_assign("error", e_call(INITIALIZE, vec![e_var("object"), e_var("id"), e_var("entry"), e_var("run")])),
            s_if(
                crate::synthetic_class::e_instance_of(e_var("error"), "\\Throwable"),
                vec![s_throw(e_var("error"))],
                vec![],
                None,
            ),
        ])
        .build()
}

/// Builds [`SKIP`]: `(mixed $object, string $class, string $name): void`. The property takes its
/// default; an object whose properties are all exempted is no longer lazy.
fn skip() -> Stmt {
    function(SKIP)
        .param("object", t_mixed())
        .param("class", TypeExpr::Str)
        .param("name", TypeExpr::Str)
        .returns(TypeExpr::Void)
        .body(vec![
            s_assign("id", e_call("spl_object_id", vec![e_var("object")])),
            s_if(
                e_not(e_call("isset", vec![e_index(state(), e_var("id"))])),
                vec![s_return_void()],
                vec![],
                None,
            ),
            s_assign("entry", e_index(state(), e_var("id"))),
            s_assign("skipped", e_index(e_var("entry"), e_int(3))),
            s_assign("slot", e_call(SLOT_OF, vec![e_var("object"), e_var("class"), e_var("name")])),
            s_if(
                e_binop(
                    e_binop(e_var("slot"), BinOp::Lt, e_int(0)),
                    BinOp::Or,
                    e_call("isset", vec![e_index(e_var("skipped"), e_var("slot"))]),
                ),
                vec![s_return_void()],
                vec![],
                None,
            ),
            s_expr(op(e_var("object"), e_index(e_var("entry"), e_int(1)), LazyOp::SwapSlot, e_var("slot"))),
            s_array_assign("skipped", e_var("slot"), e_bool(true)),
            s_if(
                e_binop(
                    e_call("count", vec![e_var("skipped")]),
                    BinOp::StrictEq,
                    object_op(LazyOp::SlotCount),
                ),
                vec![
                    s_expr(e_call(FORGET, vec![e_var("id")])),
                    s_expr(object_op(LazyOp::Unmark)),
                    s_return_void(),
                ],
                vec![],
                None,
            ),
            s_static_prop_array_assign(
                STATE,
                "objects",
                e_var("id"),
                e_array(vec![
                    e_index(e_var("entry"), e_int(0)),
                    e_index(e_var("entry"), e_int(1)),
                    e_index(e_var("entry"), e_int(2)),
                    e_var("skipped"),
                ]),
            ),
        ])
        .build()
}

/// Builds [`PROPERTY_IS_LAZY`].
fn property_is_lazy() -> Stmt {
    function(PROPERTY_IS_LAZY)
        .param("object", t_mixed())
        .param("class", TypeExpr::Str)
        .param("name", TypeExpr::Str)
        .returns(TypeExpr::Bool)
        .body(vec![
            s_assign("id", e_call("spl_object_id", vec![e_var("object")])),
            return_if(e_not(e_call("isset", vec![e_index(state(), e_var("id"))])), e_bool(false)),
            s_assign("entry", e_index(state(), e_var("id"))),
            s_assign("skipped", e_index(e_var("entry"), e_int(3))),
            s_assign("slot", e_call(SLOT_OF, vec![e_var("object"), e_var("class"), e_var("name")])),
            s_return(e_binop(
                e_binop(e_var("slot"), BinOp::GtEq, e_int(0)),
                BinOp::And,
                e_not(e_call("isset", vec![e_index(e_var("skipped"), e_var("slot"))])),
            )),
        ])
        .build()
}

/// Builds [`HOLD`]: records the object whose accesses initialize nothing and answers the previous
/// one, which the caller puts back with `null` for the object.
fn hold() -> Stmt {
    function(HOLD)
        .param("object", t_mixed())
        .param("previous", TypeExpr::Int)
        .returns(TypeExpr::Int)
        .body(vec![
            s_assign("before", e_static_prop(STATE, "held")),
            s_static_prop_assign(
                STATE,
                "held",
                e_ternary(
                    e_binop(e_var("object"), BinOp::StrictEq, e_null()),
                    e_var("previous"),
                    e_call("spl_object_id", vec![e_var("object")]),
                ),
            ),
            s_return(e_var("before")),
        ])
        .build()
}

/// Builds [`INITIALIZER`], null for an object that is not lazy.
fn initializer() -> Stmt {
    function(INITIALIZER)
        .param("object", t_mixed())
        .returns(t_mixed())
        .body(vec![s_return(e_null_coalesce(
            e_index(e_index(state(), e_call("spl_object_id", vec![e_var("object")])), e_int(0)),
            e_null(),
        ))])
        .build()
}
