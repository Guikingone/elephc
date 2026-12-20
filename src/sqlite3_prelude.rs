//! Purpose:
//! PHP's `sqlite3` extension surface (`SQLite3`, `SQLite3Stmt`, `SQLite3Result` and the
//! `SQLITE3_*` constants), built as AST over the PDO SQLite driver the program already links.
//!
//! Called from:
//! - `crate::pipeline::compile()` and the codegen test harness through `inject_if_used`, after
//!   the PDO prelude and before name resolution.
//!
//! Key details:
//! - Built with the AST builders, never parsed. Each class wraps the PDO object of the same
//!   role (`SQLite3` owns a `PDO` in silent error mode, `SQLite3Stmt` a `PDOStatement`,
//!   `SQLite3Result` the executed statement), so the bridge, the bundled SQLite and its PHP
//!   semantics are the ones `pdo_sqlite` already ships.
//! - Injection is pay-for-use: a class of the surface, or the literal
//!   `extension_loaded('sqlite3')` probe that applications gate on. Injecting records the
//!   `sqlite3` surface so `extension_loaded('sqlite3')` answers true exactly when the classes
//!   exist, and it forces the PDO prelude the wrapper stands on.
//! - A failure raises `Exception` once `enableExceptions(true)` ran, and otherwise a user-level
//!   warning with php's `SQLite3::method(): message` text, returning `false`.

use crate::parser::ast::{BinOp, CastType, Expr, Program, Stmt, TypeExpr};
use crate::synthetic_class::*;

/// The prelude group id used by declaration reachability.
pub(crate) const GROUP: &str = "sqlite3";

/// Lowercased class names whose appearance in a program means it uses the surface.
const SURFACE_NAMES: &[&str] = &["sqlite3", "sqlite3stmt", "sqlite3result", "sqlite3exception"];

/// The `SQLITE3_*` global constants and their php values.
const CONSTANTS: &[(&str, i64)] = &[
    ("SQLITE3_ASSOC", 1),
    ("SQLITE3_NUM", 2),
    ("SQLITE3_BOTH", 3),
    ("SQLITE3_INTEGER", 1),
    ("SQLITE3_FLOAT", 2),
    ("SQLITE3_TEXT", 3),
    ("SQLITE3_BLOB", 4),
    ("SQLITE3_NULL", 5),
    ("SQLITE3_OPEN_READONLY", 1),
    ("SQLITE3_OPEN_READWRITE", 2),
    ("SQLITE3_OPEN_CREATE", 4),
    ("SQLITE3_DETERMINISTIC", 2048),
];

/// Returns whether the program names the sqlite3 surface or probes for the extension.
pub fn program_uses_sqlite3(program: &Program) -> bool {
    crate::compiler_stack::with_compiler_stack(|| {
        let usage = crate::prelude_prune::usage::collect_shared(program);
        SURFACE_NAMES.iter().any(|name| usage.classes.contains(*name))
            || usage
                .constants
                .iter()
                .any(|name| name.to_ascii_uppercase().starts_with("SQLITE3_"))
            || usage.literals.contains("sqlite3")
    })
}

/// Prepends the sqlite3 declarations when the program uses the surface and declares none of it.
pub fn inject_if_used(
    program: Program,
    inventory: &mut crate::optimize::reachability::PreludeInventory,
) -> Program {
    if inventory.groups.contains_key(GROUP) || !program_uses_sqlite3(&program) {
        return program;
    }
    inject(program, inventory)
}

/// Prepends the sqlite3 declarations unconditionally (the caller already decided).
pub fn inject(
    program: Program,
    inventory: &mut crate::optimize::reachability::PreludeInventory,
) -> Program {
    if inventory.groups.contains_key(GROUP) {
        return program;
    }
    let mut combined = declarations();
    inventory.record_program(GROUP, &combined);
    combined.extend(program);
    combined
}

/// Builds the whole declaration set.
pub(crate) fn declarations() -> Program {
    internal_declarations(|| {
        let mut out: Vec<Stmt> =
            CONSTANTS.iter().map(|(name, value)| s_const(name, e_int(*value))).collect();
        out.push(class("SQLite3Exception").extends("Exception").build());
        out.push(sqlite3_class());
        out.push(stmt_class());
        out.push(result_class());
        out
    })
}

/// `$this->__pdo`.
fn pdo() -> Expr {
    e_this_prop("__pdo")
}

/// `$this->__fail('<method>', <info>)`; the statement returning `false` follows it.
fn fail(method: &str, info: Expr) -> Stmt {
    s_expr(e_method_call(e_this(), "__fail", vec![e_str(method), info]))
}

/// `SQLite3`.
fn sqlite3_class() -> Stmt {
    class("SQLite3")
        .constant("OK", e_int(0))
        .constant("DETERMINISTIC", e_int(2048))
        .private_untyped_prop("__pdo", Some(e_null()))
        .private_prop("__exceptions", TypeExpr::Bool, Some(e_bool(false)))
        .private_prop("__code", TypeExpr::Int, Some(e_int(0)))
        .private_prop("__msg", TypeExpr::Str, Some(e_str("not an error")))
        .private_prop("__changes", TypeExpr::Int, Some(e_int(0)))
        .method(
            method("__construct")
                .param("filename", TypeExpr::Str)
                .param_default("flags", TypeExpr::Int, e_int(6))
                .param_default("encryptionKey", TypeExpr::Str, e_str(""))
                .body(vec![s_expr(e_method_call(
                    e_this(),
                    "open",
                    vec![e_var("filename"), e_var("flags"), e_var("encryptionKey")],
                ))]),
        )
        .method(
            method("open")
                .param("filename", TypeExpr::Str)
                .param_default("flags", TypeExpr::Int, e_int(6))
                .param_default("encryptionKey", TypeExpr::Str, e_str(""))
                .returns(TypeExpr::Void)
                .body(vec![s_try(
                    vec![
                        s_prop_assign(
                            e_this(),
                            "__pdo",
                            e_new("PDO", vec![e_concat(e_str("sqlite:"), e_var("filename"))]),
                        ),
                        s_expr(e_method_call(
                            pdo(),
                            "setAttribute",
                            vec![
                                e_class_const("PDO", "ATTR_ERRMODE"),
                                e_class_const("PDO", "ERRMODE_SILENT"),
                            ],
                        )),
                    ],
                    vec![(
                        vec!["Throwable"],
                        Some("e"),
                        vec![s_throw(e_new(
                            "Exception",
                            vec![e_str("Unable to open database: unable to open database file")],
                        ))],
                    )],
                    None,
                )]),
        )
        .method(
            method("close")
                .returns(TypeExpr::Bool)
                .body(vec![s_prop_assign(e_this(), "__pdo", e_null()), s_return(e_bool(true))]),
        )
        .method(
            method("__fail")
                .private()
                .param("method", TypeExpr::Str)
                .param_untyped("info")
                .returns(TypeExpr::Void)
                .body(vec![
                    s_assign("code", e_int(1)),
                    s_assign("msg", e_str("unknown error")),
                    s_if(
                        e_call("is_array", vec![e_var("info")]),
                        vec![
                            s_assign("code", e_cast(CastType::Int, e_null_coalesce(e_index(e_var("info"), e_int(1)), e_int(1)))),
                            s_assign("msg", e_cast(CastType::String, e_null_coalesce(e_index(e_var("info"), e_int(2)), e_str("unknown error")))),
                        ],
                        vec![],
                        None,
                    ),
                    s_prop_assign(e_this(), "__code", e_var("code")),
                    s_prop_assign(e_this(), "__msg", e_var("msg")),
                    // php words a failed prepare (query, querySingle, prepare) differently from a
                    // failed step.
                    s_assign(
                        "detail",
                        e_ternary(
                            e_call("in_array", vec![e_var("method"), e_array(vec![e_str("query"), e_str("querySingle"), e_str("prepare")])]),
                            e_concat(e_str("Unable to prepare statement: "), e_var("msg")),
                            e_var("msg"),
                        ),
                    ),
                    s_if(
                        e_this_prop("__exceptions"),
                        vec![s_throw(e_new("SQLite3Exception", vec![e_var("detail"), e_var("code")]))],
                        vec![],
                        Some(vec![s_expr(e_call(
                            "__elephc_internal_warning",
                            vec![e_concat_all(vec![
                                e_str("Warning: "),
                                e_ternary(
                                    e_binop(e_var("method"), BinOp::StrictEq, e_str("execute")),
                                    e_str("SQLite3Stmt::"),
                                    e_str("SQLite3::"),
                                ),
                                e_var("method"),
                                e_str("(): "),
                                e_var("detail"),
                                e_str("\n"),
                            ])],
                        ))]),
                    ),
                ]),
        )
        .method(
            method("exec")
                .param("query", TypeExpr::Str)
                .returns(TypeExpr::Bool)
                .body(vec![
                    s_assign("r", e_method_call(pdo(), "exec", vec![e_var("query")])),
                    s_if(
                        e_binop(e_var("r"), BinOp::StrictEq, e_bool(false)),
                        vec![
                            fail("exec", e_method_call(pdo(), "errorInfo", vec![])),
                            s_return(e_bool(false)),
                        ],
                        vec![],
                        None,
                    ),
                    s_prop_assign(e_this(), "__changes", e_cast(CastType::Int, e_var("r"))),
                    s_return(e_bool(true)),
                ]),
        )
        .method(
            method("query")
                .param("query", TypeExpr::Str)
                .returns(t_union(vec![t_class("SQLite3Result"), TypeExpr::False]))
                .body(vec![
                    s_assign("s", e_method_call(pdo(), "query", vec![e_var("query")])),
                    s_if(
                        e_binop(e_var("s"), BinOp::StrictEq, e_bool(false)),
                        vec![
                            fail("query", e_method_call(pdo(), "errorInfo", vec![])),
                            s_return(e_bool(false)),
                        ],
                        vec![],
                        None,
                    ),
                    s_return(e_new("SQLite3Result", vec![e_var("s")])),
                ]),
        )
        .method(
            method("querySingle")
                .param("query", TypeExpr::Str)
                .param_default("entireRow", TypeExpr::Bool, e_bool(false))
                .returns(t_mixed())
                .body(vec![
                    s_assign("s", e_method_call(pdo(), "query", vec![e_var("query")])),
                    s_if(
                        e_binop(e_var("s"), BinOp::StrictEq, e_bool(false)),
                        vec![
                            fail("querySingle", e_method_call(pdo(), "errorInfo", vec![])),
                            s_return(e_bool(false)),
                        ],
                        vec![],
                        None,
                    ),
                    s_assign("row", e_method_call(e_var("s"), "fetch", vec![e_class_const("PDO", "FETCH_ASSOC")])),
                    s_if(
                        e_binop(e_var("row"), BinOp::StrictEq, e_bool(false)),
                        vec![s_return(e_ternary(e_var("entireRow"), e_array(vec![]), e_null()))],
                        vec![],
                        None,
                    ),
                    s_if(
                        e_var("entireRow"),
                        vec![s_return(e_var("row"))],
                        vec![],
                        None,
                    ),
                    s_return(e_call("reset", vec![e_var("row")])),
                ]),
        )
        .method(
            method("prepare")
                .param("query", TypeExpr::Str)
                .returns(t_union(vec![t_class("SQLite3Stmt"), TypeExpr::False]))
                .body(vec![
                    s_assign("s", e_method_call(pdo(), "prepare", vec![e_var("query")])),
                    s_if(
                        e_binop(e_var("s"), BinOp::StrictEq, e_bool(false)),
                        vec![
                            fail("prepare", e_method_call(pdo(), "errorInfo", vec![])),
                            s_return(e_bool(false)),
                        ],
                        vec![],
                        None,
                    ),
                    s_return(e_new("SQLite3Stmt", vec![e_this(), e_var("s"), e_var("query")])),
                ]),
        )
        .method(
            method("lastInsertRowID")
                .returns(TypeExpr::Int)
                .body(vec![s_return(e_cast(CastType::Int, e_method_call(pdo(), "lastInsertId", vec![])))]),
        )
        .method(
            method("changes")
                .returns(TypeExpr::Int)
                .body(vec![s_return(e_this_prop("__changes"))]),
        )
        .method(
            method("__noteChanges")
                .param("count", TypeExpr::Int)
                .returns(TypeExpr::Void)
                .body(vec![s_prop_assign(e_this(), "__changes", e_var("count"))]),
        )
        .method(
            method("__failFrom")
                .param("method", TypeExpr::Str)
                .param_untyped("info")
                .returns(TypeExpr::Void)
                .body(vec![s_expr(e_method_call(
                    e_this(),
                    "__fail",
                    vec![e_var("method"), e_var("info")],
                ))]),
        )
        .method(
            method("lastErrorCode")
                .returns(TypeExpr::Int)
                .body(vec![s_return(e_this_prop("__code"))]),
        )
        .method(
            method("lastExtendedErrorCode")
                .returns(TypeExpr::Int)
                .body(vec![s_return(e_this_prop("__code"))]),
        )
        .method(
            method("lastErrorMsg")
                .returns(TypeExpr::Str)
                .body(vec![s_return(e_this_prop("__msg"))]),
        )
        .method(
            method("busyTimeout")
                .param("milliseconds", TypeExpr::Int)
                .returns(TypeExpr::Bool)
                .body(vec![s_return(e_method_call(
                    pdo(),
                    "setAttribute",
                    vec![
                        e_class_const("PDO", "ATTR_TIMEOUT"),
                        e_binop(e_var("milliseconds"), BinOp::Div, e_int(1000)),
                    ],
                ))]),
        )
        .method(
            method("enableExceptions")
                .param_default("enable", TypeExpr::Bool, e_bool(false))
                .returns(TypeExpr::Bool)
                .body(vec![
                    s_assign("previous", e_this_prop("__exceptions")),
                    s_prop_assign(e_this(), "__exceptions", e_var("enable")),
                    s_return(e_var("previous")),
                ]),
        )
        .method(
            method("escapeString")
                .static_()
                .param("string", TypeExpr::Str)
                .returns(TypeExpr::Str)
                .body(vec![s_return(e_call(
                    "str_replace",
                    vec![e_str("'"), e_str("''"), e_var("string")],
                ))]),
        )
        .method(
            method("version")
                .static_()
                .returns(t_array())
                .body(vec![
                    s_assign("p", e_new("PDO", vec![e_str("sqlite::memory:")])),
                    s_assign(
                        "v",
                        e_cast(
                            CastType::String,
                            e_method_call(
                                e_method_call(e_var("p"), "query", vec![e_str("select sqlite_version()")]),
                                "fetchColumn",
                                vec![],
                            ),
                        ),
                    ),
                    s_assign("parts", e_call("explode", vec![e_str("."), e_var("v")])),
                    s_return(e_array_assoc(vec![
                        (e_str("versionString"), e_var("v")),
                        (
                            e_str("versionNumber"),
                            e_binop(
                                e_binop(
                                    e_binop(e_cast(CastType::Int, e_index(e_var("parts"), e_int(0))), BinOp::Mul, e_int(1_000_000)),
                                    BinOp::Add,
                                    e_binop(e_cast(CastType::Int, e_index(e_var("parts"), e_int(1))), BinOp::Mul, e_int(1000)),
                                ),
                                BinOp::Add,
                                e_cast(CastType::Int, e_index(e_var("parts"), e_int(2))),
                            ),
                        ),
                    ])),
                ]),
        )
        .build()
}

/// `SQLite3Stmt`.
fn stmt_class() -> Stmt {
    class("SQLite3Stmt")
        .private_untyped_prop("__db", Some(e_null()))
        .private_untyped_prop("__stmt", Some(e_null()))
        .private_prop("__sql", TypeExpr::Str, Some(e_str("")))
        .private_prop("__bound", t_array(), Some(e_array(vec![])))
        .private_prop("__refs", t_array(), Some(e_array(vec![])))
        .method(
            method("__construct")
                .param("sqlite3", t_class("SQLite3"))
                .param_untyped("stmt")
                .param("sql", TypeExpr::Str)
                .body(vec![
                    s_prop_assign(e_this(), "__db", e_var("sqlite3")),
                    s_prop_assign(e_this(), "__stmt", e_var("stmt")),
                    s_prop_assign(e_this(), "__sql", e_var("sql")),
                ]),
        )
        .method(
            method("bindValue")
                .param_untyped("param")
                .param_untyped("value")
                .param_default("type", TypeExpr::Int, e_int(3))
                .returns(TypeExpr::Bool)
                .body(vec![
                    s_if(
                        e_call("is_string", vec![e_var("param")]),
                        vec![s_if(
                            e_binop(e_call("substr", vec![e_var("param"), e_int(0), e_int(1)]), BinOp::StrictNotEq, e_str(":")),
                            vec![s_assign("param", e_concat(e_str(":"), e_var("param")))],
                            vec![],
                            None,
                        )],
                        vec![],
                        None,
                    ),
                    s_prop_array_assign(e_this(), "__bound", e_var("param"), e_array(vec![e_var("value"), e_var("type"), e_bool(false)])),
                    s_return(e_bool(true)),
                ]),
        )
        .method(
            method("bindParam")
                .param_untyped("param")
                .param_by_ref("value", None)
                .param_default("type", TypeExpr::Int, e_int(3))
                .returns(TypeExpr::Bool)
                .body(vec![
                    s_if(
                        e_call("is_string", vec![e_var("param")]),
                        vec![s_if(
                            e_binop(e_call("substr", vec![e_var("param"), e_int(0), e_int(1)]), BinOp::StrictNotEq, e_str(":")),
                            vec![s_assign("param", e_concat(e_str(":"), e_var("param")))],
                            vec![],
                            None,
                        )],
                        vec![],
                        None,
                    ),
                    // `__refs` holds a reference to the caller's variable (execute() reads it then);
                    // the `__bound` pair only records the type and that the value lives there.
                    s_prop_array_assign(e_this(), "__refs", e_var("param"), e_ref(e_var("value"))),
                    s_prop_array_assign(e_this(), "__bound", e_var("param"), e_array(vec![e_null(), e_var("type"), e_bool(true)])),
                    s_return(e_bool(true)),
                ]),
        )
        .method(
            method("clear")
                .returns(TypeExpr::Bool)
                .body(vec![
                    s_prop_assign(e_this(), "__bound", e_array(vec![])),
                    s_prop_assign(e_this(), "__refs", e_array(vec![])),
                    s_return(e_bool(true)),
                ]),
        )
        .method(
            method("reset")
                .returns(TypeExpr::Bool)
                .body(vec![s_return(e_bool(true))]),
        )
        .method(
            method("close")
                .returns(TypeExpr::Bool)
                .body(vec![s_return(e_bool(true))]),
        )
        .method(
            method("paramCount")
                .returns(TypeExpr::Int)
                .body(param_count_body()),
        )
        .method(
            method("getSQL")
                .param_default("expand", TypeExpr::Bool, e_bool(false))
                .returns(TypeExpr::Str)
                .body(vec![s_return(e_this_prop("__sql"))]),
        )
        .method(
            method("readOnly")
                .returns(TypeExpr::Bool)
                .body(vec![s_return(e_call(
                    "str_starts_with",
                    vec![e_call("strtolower", vec![e_call("ltrim", vec![e_this_prop("__sql")])]), e_str("select")],
                ))]),
        )
        .method(
            method("execute")
                .returns(t_mixed())
                .body(vec![
                    s_assign("stmt", e_this_prop("__stmt")),
                    s_foreach(
                        e_this_prop("__bound"),
                        Some("k"),
                        "pair",
                        vec![
                            s_assign("t", e_index(e_var("pair"), e_int(1))),
                            s_assign(
                                "pdoType",
                                e_match(
                                    e_var("t"),
                                    vec![
                                        (vec![e_int(1)], e_class_const("PDO", "PARAM_INT")),
                                        (vec![e_int(5)], e_class_const("PDO", "PARAM_NULL")),
                                        (vec![e_int(4)], e_class_const("PDO", "PARAM_LOB")),
                                    ],
                                    Some(e_class_const("PDO", "PARAM_STR")),
                                ),
                            ),
                            s_if(
                                e_binop(e_var("t"), BinOp::StrictEq, e_int(5)),
                                vec![s_expr(e_method_call(
                                    e_var("stmt"),
                                    "bindValue",
                                    vec![e_var("k"), e_null(), e_var("pdoType")],
                                ))],
                                vec![],
                                Some(vec![s_expr(e_method_call(
                                    e_var("stmt"),
                                    "bindValue",
                                    vec![
                                        e_var("k"),
                                        e_ternary(
                                            e_index(e_var("pair"), e_int(2)),
                                            e_index(e_this_prop("__refs"), e_var("k")),
                                            e_index(e_var("pair"), e_int(0)),
                                        ),
                                        e_var("pdoType"),
                                    ],
                                ))]),
                            ),
                        ],
                    ),
                    s_if(
                        e_not(e_method_call(e_var("stmt"), "execute", vec![])),
                        vec![
                            s_expr(e_method_call(
                                e_this_prop("__db"),
                                "__failFrom",
                                vec![e_str("execute"), e_method_call(e_var("stmt"), "errorInfo", vec![])],
                            )),
                            s_return(e_bool(false)),
                        ],
                        vec![],
                        None,
                    ),
                    s_expr(e_method_call(
                        e_this_prop("__db"),
                        "__noteChanges",
                        vec![e_cast(CastType::Int, e_method_call(e_var("stmt"), "rowCount", vec![]))],
                    )),
                    s_return(e_new("SQLite3Result", vec![e_var("stmt")])),
                ]),
        )
        .build()
}

/// Body of `SQLite3Stmt::paramCount()`: scans the SQL like sqlite's tokenizer does for
/// placeholders and returns the largest parameter index (`?`, `?N`, and each distinct `:a`,
/// `@a`, `$a` take the next index), skipping quoted text and comments.
fn param_count_body() -> Vec<Stmt> {
    let sql_at = |i: &str| e_index(e_var("sql"), e_var(i));
    let adv = |name: &str, by: Expr| s_assign(name, e_binop(e_var(name), BinOp::Add, by));
    let skip_to = |needle: Expr, past: i64| {
        vec![
            s_assign("j", e_call("strpos", vec![e_var("sql"), needle, e_binop(e_var("i"), BinOp::Add, e_int(1))])),
            s_if(e_binop(e_var("j"), BinOp::StrictEq, e_bool(false)), vec![s_break(1)], vec![], None),
            s_assign("i", e_binop(e_var("j"), BinOp::Add, e_int(past))),
            s_continue(1),
        ]
    };
    let ident_char = |idx: Expr| {
        e_binop(
            e_call("ctype_alnum", vec![idx.clone()]),
            BinOp::Or,
            e_binop(idx, BinOp::StrictEq, e_str("_")),
        )
    };
    vec![
        s_assign("sql", e_this_prop("__sql")),
        s_assign("n", e_call("strlen", vec![e_var("sql")])),
        s_assign("i", e_int(0)),
        s_assign("max", e_int(0)),
        s_assign("names", e_array(vec![])),
        s_while(
            e_binop(e_var("i"), BinOp::Lt, e_var("n")),
            vec![
                s_assign("c", sql_at("i")),
                s_if(
                    e_binop(
                        e_binop(e_binop(e_var("c"), BinOp::StrictEq, e_str("'")), BinOp::Or, e_binop(e_var("c"), BinOp::StrictEq, e_str("\""))),
                        BinOp::Or,
                        e_binop(e_var("c"), BinOp::StrictEq, e_str("`")),
                    ),
                    skip_to(e_var("c"), 1),
                    vec![],
                    None,
                ),
                s_if(
                    e_binop(
                        e_binop(e_var("c"), BinOp::StrictEq, e_str("-")),
                        BinOp::And,
                        e_binop(e_call("substr", vec![e_var("sql"), e_var("i"), e_int(2)]), BinOp::StrictEq, e_str("--")),
                    ),
                    skip_to(e_str("\n"), 1),
                    vec![],
                    None,
                ),
                s_if(
                    e_binop(
                        e_binop(e_var("c"), BinOp::StrictEq, e_str("/")),
                        BinOp::And,
                        e_binop(e_call("substr", vec![e_var("sql"), e_var("i"), e_int(2)]), BinOp::StrictEq, e_str("/*")),
                    ),
                    skip_to(e_str("*/"), 2),
                    vec![],
                    None,
                ),
                s_if(
                    e_binop(e_var("c"), BinOp::StrictEq, e_str("?")),
                    vec![
                        s_assign("j", e_binop(e_var("i"), BinOp::Add, e_int(1))),
                        s_while(
                            e_binop(
                                e_binop(e_var("j"), BinOp::Lt, e_var("n")),
                                BinOp::And,
                                e_call("ctype_digit", vec![sql_at("j")]),
                            ),
                            vec![adv("j", e_int(1))],
                        ),
                        s_assign("idx", e_binop(e_var("max"), BinOp::Add, e_int(1))),
                        s_if(
                            e_binop(e_var("j"), BinOp::Gt, e_binop(e_var("i"), BinOp::Add, e_int(1))),
                            vec![s_assign(
                                "idx",
                                e_cast(
                                    CastType::Int,
                                    e_call(
                                        "substr",
                                        vec![
                                            e_var("sql"),
                                            e_binop(e_var("i"), BinOp::Add, e_int(1)),
                                            e_binop(e_binop(e_var("j"), BinOp::Sub, e_var("i")), BinOp::Sub, e_int(1)),
                                        ],
                                    ),
                                ),
                            )],
                            vec![],
                            None,
                        ),
                        s_if(e_binop(e_var("idx"), BinOp::Gt, e_var("max")), vec![s_assign("max", e_var("idx"))], vec![], None),
                        s_assign("i", e_var("j")),
                        s_continue(1),
                    ],
                    vec![],
                    None,
                ),
                s_if(
                    e_binop(
                        e_binop(e_binop(e_var("c"), BinOp::StrictEq, e_str(":")), BinOp::Or, e_binop(e_var("c"), BinOp::StrictEq, e_str("@"))),
                        BinOp::Or,
                        e_binop(e_var("c"), BinOp::StrictEq, e_str("$")),
                    ),
                    vec![
                        s_assign("j", e_binop(e_var("i"), BinOp::Add, e_int(1))),
                        s_while(
                            e_binop(e_binop(e_var("j"), BinOp::Lt, e_var("n")), BinOp::And, ident_char(sql_at("j"))),
                            vec![adv("j", e_int(1))],
                        ),
                        s_if(
                            e_binop(e_var("j"), BinOp::Gt, e_binop(e_var("i"), BinOp::Add, e_int(1))),
                            vec![
                                s_assign("name", e_call("substr", vec![e_var("sql"), e_var("i"), e_binop(e_var("j"), BinOp::Sub, e_var("i"))])),
                                s_if(
                                    e_not(e_call("array_key_exists", vec![e_var("name"), e_var("names")])),
                                    vec![
                                        adv("max", e_int(1)),
                                        s_array_assign("names", e_var("name"), e_var("max")),
                                    ],
                                    vec![],
                                    None,
                                ),
                            ],
                            vec![],
                            None,
                        ),
                        s_assign("i", e_var("j")),
                        s_continue(1),
                    ],
                    vec![],
                    None,
                ),
                adv("i", e_int(1)),
            ],
        ),
        s_return(e_var("max")),
    ]
}

/// `SQLite3Result`.
fn result_class() -> Stmt {
    class("SQLite3Result")
        .private_untyped_prop("__stmt", Some(e_null()))
        .private_prop("__names", t_array(), Some(e_array(vec![])))
        .private_prop("__done", TypeExpr::Bool, Some(e_bool(false)))
        .private_untyped_prop("__row", Some(e_bool(false)))
        .method(
            method("__construct")
                .param_untyped("stmt")
                .body(vec![s_prop_assign(e_this(), "__stmt", e_var("stmt"))]),
        )
        .method(
            method("numColumns")
                .returns(TypeExpr::Int)
                .body(vec![s_return(e_method_call(e_this_prop("__stmt"), "columnCount", vec![]))]),
        )
        .method(
            method("columnName")
                .param("column", TypeExpr::Int)
                .returns(t_mixed())
                .body(vec![
                    s_if(
                        e_binop(
                            e_binop(e_var("column"), BinOp::Lt, e_int(0)),
                            BinOp::Or,
                            e_binop(e_var("column"), BinOp::GtEq, e_method_call(e_this_prop("__stmt"), "columnCount", vec![])),
                        ),
                        vec![s_return(e_bool(false))],
                        vec![],
                        None,
                    ),
                    s_assign("meta", e_method_call(e_this_prop("__stmt"), "getColumnMeta", vec![e_var("column")])),
                    s_return(e_index(e_var("meta"), e_str("name"))),
                ]),
        )
        .method(
            method("columnType")
                .param("column", TypeExpr::Int)
                .returns(t_mixed())
                .body(vec![
                    s_if(
                        e_not(e_call("is_array", vec![e_this_prop("__row")])),
                        vec![s_return(e_bool(false))],
                        vec![],
                        None,
                    ),
                    s_if(
                        e_not(e_call("array_key_exists", vec![e_var("column"), e_this_prop("__row")])),
                        vec![s_return(e_bool(false))],
                        vec![],
                        None,
                    ),
                    s_assign("v", e_index(e_this_prop("__row"), e_var("column"))),
                    s_if(e_call("is_int", vec![e_var("v")]), vec![s_return(e_int(1))], vec![], None),
                    s_if(e_call("is_float", vec![e_var("v")]), vec![s_return(e_int(2))], vec![], None),
                    s_if(e_call("is_null", vec![e_var("v")]), vec![s_return(e_int(5))], vec![], None),
                    // The driver hands blobs back as strings; its column metadata keeps the
                    // storage class (`sqlite3_column_type()` == SQLITE_BLOB) as the `blob` flag.
                    s_assign("meta", e_method_call(e_this_prop("__stmt"), "getColumnMeta", vec![e_var("column")])),
                    s_if(
                        e_call("is_array", vec![e_index(e_var("meta"), e_str("flags"))]),
                        vec![s_if(
                            e_call("in_array", vec![e_str("blob"), e_index(e_var("meta"), e_str("flags"))]),
                            vec![s_return(e_int(4))],
                            vec![],
                            None,
                        )],
                        vec![],
                        None,
                    ),
                    s_return(e_int(3)),
                ]),
        )
        .method(
            method("fetchArray")
                .param_default("mode", TypeExpr::Int, e_int(3))
                .returns(t_mixed())
                .body(vec![
                    // sqlite3_step() after SQLITE_DONE restarts the statement, as php shows.
                    s_if(
                        e_this_prop("__done"),
                        vec![
                            s_prop_assign(e_this(), "__done", e_bool(false)),
                            s_expr(e_method_call(e_this_prop("__stmt"), "execute", vec![])),
                        ],
                        vec![],
                        None,
                    ),
                    s_assign("row", e_method_call(e_this_prop("__stmt"), "fetch", vec![e_class_const("PDO", "FETCH_NUM")])),
                    s_prop_assign(e_this(), "__row", e_var("row")),
                    s_if(
                        e_binop(e_var("row"), BinOp::StrictEq, e_bool(false)),
                        vec![s_prop_assign(e_this(), "__done", e_bool(true)), s_return(e_bool(false))],
                        vec![],
                        None,
                    ),
                    s_if(
                        e_binop(e_var("mode"), BinOp::StrictEq, e_int(2)),
                        vec![s_return(e_var("row"))],
                        vec![],
                        None,
                    ),
                    s_assign("out", e_array(vec![])),
                    s_foreach(
                        e_var("row"),
                        Some("i"),
                        "value",
                        vec![
                            s_if(
                                e_binop(e_binop(e_var("mode"), BinOp::BitAnd, e_int(2)), BinOp::NotEq, e_int(0)),
                                vec![s_array_assign("out", e_var("i"), e_var("value"))],
                                vec![],
                                None,
                            ),
                            s_if(
                                e_binop(e_binop(e_var("mode"), BinOp::BitAnd, e_int(1)), BinOp::NotEq, e_int(0)),
                                vec![
                                    s_assign("meta", e_method_call(e_this_prop("__stmt"), "getColumnMeta", vec![e_var("i")])),
                                    s_array_assign("out", e_index(e_var("meta"), e_str("name")), e_var("value")),
                                ],
                                vec![],
                                None,
                            ),
                        ],
                    ),
                    s_return(e_var("out")),
                ]),
        )
        .method(
            method("reset")
                .returns(TypeExpr::Bool)
                .body(vec![
                    s_prop_assign(e_this(), "__row", e_bool(false)),
                    s_prop_assign(e_this(), "__done", e_bool(false)),
                    s_return(e_method_call(e_this_prop("__stmt"), "execute", vec![])),
                ]),
        )
        .method(
            method("finalize")
                .returns(TypeExpr::Bool)
                .body(vec![s_return(e_bool(true))]),
        )
        .build()
}
