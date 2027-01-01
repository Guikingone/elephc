//! Purpose:
//! Declares the PHP functions that print `phpinfo()` at run time.
//!
//! Called from:
//! - `super::inject_if_used`.
//!
//! Key details:
//! - The layout follows php-src's `ext/standard/info.c`, in its text form on the console and its
//!   HTML form under a web server.
//! - Values come from the running program: `ini_get_all()`, `getenv()`, the superglobals, the
//!   loaded extensions. Only module descriptions and build facts are baked in.

use super::tables::{license, BOOLEANS, CREDITS};
use crate::parser::ast::{BinOp, CastType, Expr, Program, Stmt, TypeExpr};
use crate::synthetic_class::{
    function, e_array, e_array_assoc, e_binop, e_bool, e_call, e_cast, e_const, e_index, e_int, e_not, e_null, e_null_coalesce, e_str, e_ternary, e_var, s_array_assign, s_array_push, s_assign, s_continue, s_echo, s_expr, s_foreach, s_if, s_return, s_return_void, s_synthetic, t_array, t_mixed,
};

/// Every declaration of the page; `curl` tells whether the program holds the curl functions.
pub(super) fn declarations(web: bool, curl: bool, head: &str, zend: &str, general: &str, modules: &str) -> Program {
    vec![
        decl_fn_elephc_phpinfo_row(),
        decl_fn_elephc_phpinfo_section(),
        decl_fn_elephc_phpinfo_lines(),
        decl_fn_elephc_phpinfo_ini_text(),
        decl_fn_elephc_phpinfo_ini(),
        decl_fn_elephc_phpinfo_variables(),
        decl_fn_elephc_phpinfo_rule(),
        decl_fn_elephc_phpinfo_pairs(),
        if curl { decl_fn_elephc_phpinfo_curl_lines() } else { curl_lines_without_curl() },
        decl_fn_elephc_phpinfo_modules(modules),
        decl_fn_elephc_phpinfo_configuration(),
        decl_fn_elephc_phpinfo(web, head, zend, general),
    ]
}

/// The module's rows alone, for a program that never loads curl.
fn curl_lines_without_curl() -> Stmt {
    function("__elephc_phpinfo_curl_lines").param("lines", TypeExpr::Str).returns(TypeExpr::Str)
        .returning(e_var("lines")).build()
}

/// The engine notice; `zend` is what `zend_version()` answers.
fn engine(zend: &str) -> Expr {
    let join = |left, right| e_binop(left, BinOp::Concat, right);
    join(
        join(
            join(join(e_str("Zend Engine v"), e_str(zend)), e_str(", Copyright (c) Zend Technologies\n    with Zend OPcache v")),
            e_const("PHP_VERSION"),
        ),
        e_str(", Copyright (c), by Zend Technologies\n"),
    )
}

/// `__elephc_phpinfo_row`: One `name => value` row.
fn decl_fn_elephc_phpinfo_row() -> Stmt {
    function("__elephc_phpinfo_row")
        .param("html", TypeExpr::Bool)
        .param("name", TypeExpr::Str)
        .param("value", TypeExpr::Str)
        .keep_unread_params()
        .returns(TypeExpr::Void)
        .body(vec![
            s_if(
                e_var("html"),
                vec![
                    s_synthetic(vec![
                        s_echo(e_str("<tr><td class=\"e\">")),
                        s_echo(e_call("htmlspecialchars", vec![e_var("name"), e_int(3), e_str("UTF-8")])),
                        s_echo(e_str(" </td><td class=\"v\">")),
                    ]),
                    s_synthetic(vec![
                        s_echo(e_ternary(e_binop(e_var("value"), BinOp::StrictEq, e_str("")), e_str("<i>no value</i>"), e_call("htmlspecialchars", vec![e_var("value"), e_int(3), e_str("UTF-8")]))),
                        s_echo(e_str(" </td></tr>\n")),
                    ]),
                    s_return_void(),
                ],
                vec![],
                None,
            ),
            s_synthetic(vec![
                s_echo(e_var("name")),
                s_echo(e_str(" => ")),
                s_echo(e_ternary(e_binop(e_var("value"), BinOp::StrictEq, e_str("")), e_str(" "), e_var("value"))),
                s_echo(e_str("\n")),
            ]),
        ])
        .build()
}

/// `__elephc_phpinfo_section`: A heading between two tables.
fn decl_fn_elephc_phpinfo_section() -> Stmt {
    function("__elephc_phpinfo_section")
        .param("html", TypeExpr::Bool)
        .param("name", TypeExpr::Str)
        .returns(TypeExpr::Void)
        .body(vec![
            s_echo(e_ternary(e_var("html"), e_binop(e_binop(e_str("<h2>"), BinOp::Concat, e_var("name")), BinOp::Concat, e_str("</h2>\n")), e_binop(e_binop(e_str("\n"), BinOp::Concat, e_var("name")), BinOp::Concat, e_str("\n")))),
        ])
        .build()
}

/// `__elephc_phpinfo_lines`: Lays out a module description: a line is a row, `-` starts another table, `!` a header row, `=` a boxed notice whose lines `|` separates.
fn decl_fn_elephc_phpinfo_lines() -> Stmt {
    function("__elephc_phpinfo_lines")
        .param("html", TypeExpr::Bool)
        .param("text", TypeExpr::Str)
        .returns(TypeExpr::Void)
        .body(vec![
            s_assign("open", e_bool(false)),
            s_foreach(e_call("explode", vec![e_str("\n"), e_var("text")]), None, "line", vec![
                s_if(
                    e_binop(e_var("line"), BinOp::StrictEq, e_str("-")),
                    vec![
                        s_if(
                            e_binop(e_var("html"), BinOp::And, e_var("open")),
                            vec![
                                s_echo(e_str("</table>\n")),
                            ],
                            vec![],
                            None,
                        ),
                        s_assign("open", e_bool(false)),
                        s_continue(1),
                    ],
                    vec![],
                    None,
                ),
                s_if(
                    e_binop(e_var("line"), BinOp::StrictEq, e_str("")),
                    vec![
                        s_continue(1),
                    ],
                    vec![],
                    None,
                ),
                s_if(
                    e_not(e_var("open")),
                    vec![
                        s_echo(e_ternary(e_var("html"), e_str("<table>\n"), e_str("\n"))),
                        s_assign("open", e_bool(true)),
                    ],
                    vec![],
                    None,
                ),
                s_assign("cut", e_call("strpos", vec![e_var("line"), e_str(" => ")])),
                s_assign("mark", e_call("substr", vec![e_var("line"), e_int(0), e_int(1)])),
                s_if(
                    e_binop(e_var("mark"), BinOp::StrictEq, e_str("!")),
                    vec![
                        s_echo(e_ternary(e_var("html"), e_binop(e_binop(e_str("<tr class=\"h\"><th>"), BinOp::Concat, e_call("substr", vec![e_var("line"), e_int(1)])), BinOp::Concat, e_str("</th></tr>\n")), e_binop(e_call("substr", vec![e_var("line"), e_int(1)]), BinOp::Concat, e_str("\n")))),
                    ],
                    vec![
                    (e_binop(e_var("mark"), BinOp::StrictEq, e_str("=")), vec![
                        s_echo(e_ternary(e_var("html"), e_binop(e_binop(e_str("<tr class=\"v\"><td>\n"), BinOp::Concat, e_call("str_replace", vec![e_str("|"), e_str("<br />"), e_call("substr", vec![e_var("line"), e_int(1)])])), BinOp::Concat, e_str("</td></tr>\n")), e_binop(e_str("\n"), BinOp::Concat, e_call("str_replace", vec![e_str("|"), e_str("\n"), e_call("substr", vec![e_var("line"), e_int(1)])])))),
                    ]),
                    (e_binop(e_var("cut"), BinOp::StrictNotEq, e_bool(false)), vec![
                        s_expr(e_call("__elephc_phpinfo_row", vec![e_var("html"), e_call("substr", vec![e_var("line"), e_int(0), e_var("cut")]), e_call("substr", vec![e_var("line"), e_binop(e_var("cut"), BinOp::Add, e_int(4))])])),
                    ]),
                ],
                    Some(vec![
                    s_echo(e_ternary(e_var("html"), e_binop(e_binop(e_str("<tr><td class=\"e\">"), BinOp::Concat, e_var("line")), BinOp::Concat, e_str(" </td></tr>\n")), e_binop(e_var("line"), BinOp::Concat, e_str("\n")))),
                ]),
                ),
            ]),
            s_if(
                e_binop(e_var("html"), BinOp::And, e_var("open")),
                vec![
                    s_echo(e_str("</table>\n")),
                ],
                vec![],
                None,
            ),
        ])
        .build()
}

/// `__elephc_phpinfo_ini_text`: One directive value as php's displayers show it: booleans as `On`/`Off`, no value, colours, unlimited counts.
fn decl_fn_elephc_phpinfo_ini_text() -> Stmt {
    function("__elephc_phpinfo_ini_text")
        .param("html", TypeExpr::Bool)
        .param("name", TypeExpr::Str)
        .param("value", t_mixed())
        .returns(TypeExpr::Str)
        .body(vec![
            s_assign("text", e_ternary(e_call("is_null", vec![e_var("value")]), e_str(""), e_cast(CastType::String, e_var("value")))),
            s_assign("lower", e_call("strtolower", vec![e_var("text")])),
            s_assign("on", e_binop(e_binop(e_binop(e_binop(e_binop(e_var("lower"), BinOp::StrictEq, e_str("on")), BinOp::Or, e_binop(e_var("lower"), BinOp::StrictEq, e_str("yes"))), BinOp::Or, e_binop(e_var("lower"), BinOp::StrictEq, e_str("true"))), BinOp::Or, e_binop(e_var("lower"), BinOp::StrictEq, e_str("stdout"))), BinOp::Or, e_binop(e_cast(CastType::Int, e_var("text")), BinOp::StrictNotEq, e_int(0)))),
            s_if(
                e_binop(e_var("name"), BinOp::StrictEq, e_str("display_errors")),
                vec![
                    s_if(
                        e_var("html"),
                        vec![
                            s_return(e_ternary(e_binop(e_var("on"), BinOp::Or, e_binop(e_var("lower"), BinOp::StrictEq, e_str("stderr"))), e_str("On"), e_str("Off"))),
                        ],
                        vec![],
                        None,
                    ),
                    s_return(e_ternary(e_binop(e_binop(e_var("lower"), BinOp::StrictEq, e_str("stderr")), BinOp::Or, e_binop(e_var("text"), BinOp::StrictEq, e_str("2"))), e_str("STDERR"), e_ternary(e_var("on"), e_str("STDOUT"), e_str("Off")))),
                ],
                vec![],
                None,
            ),
            s_if(
                e_call("str_contains", vec![e_str(BOOLEANS), e_binop(e_binop(e_str(" "), BinOp::Concat, e_var("name")), BinOp::Concat, e_str(" "))]),
                vec![
                    s_return(e_ternary(e_binop(e_var("on"), BinOp::And, e_binop(e_var("lower"), BinOp::StrictNotEq, e_str("stdout"))), e_str("On"), e_str("Off"))),
                ],
                vec![],
                None,
            ),
            s_if(
                e_binop(e_var("text"), BinOp::StrictEq, e_str("")),
                vec![
                    s_return(e_ternary(e_var("html"), e_str("<i>no value</i>"), e_str("no value"))),
                ],
                vec![],
                None,
            ),
            s_if(
                e_call("str_starts_with", vec![e_var("name"), e_str("highlight.")]),
                vec![
                    s_return(e_binop(e_binop(e_binop(e_binop(e_str("<span style=\"color: "), BinOp::Concat, e_var("text")), BinOp::Concat, e_str("\">")), BinOp::Concat, e_var("text")), BinOp::Concat, e_str("</span>"))),
                ],
                vec![],
                None,
            ),
            s_if(
                e_binop(e_binop(e_var("text"), BinOp::StrictEq, e_str("-1")), BinOp::And, e_binop(e_call("str_ends_with", vec![e_var("name"), e_str(".max_links")]), BinOp::Or, e_call("str_ends_with", vec![e_var("name"), e_str(".max_persistent")]))),
                vec![
                    s_return(e_str("Unlimited")),
                ],
                vec![],
                None,
            ),
            s_return(e_ternary(e_var("html"), e_call("htmlspecialchars", vec![e_var("text"), e_int(3), e_str("UTF-8")]), e_var("text"))),
        ])
        .build()
}

/// `__elephc_phpinfo_ini`: The directives table of one module.
fn decl_fn_elephc_phpinfo_ini() -> Stmt {
    function("__elephc_phpinfo_ini")
        .param("html", TypeExpr::Bool)
        .param("rows", t_array())
        .returns(TypeExpr::Void)
        .body(vec![
            s_if(
                e_binop(e_call("count", vec![e_var("rows")]), BinOp::StrictEq, e_int(0)),
                vec![
                    s_return_void(),
                ],
                vec![],
                None,
            ),
            s_echo(e_ternary(e_var("html"), e_str("<table>\n<tr class=\"h\"><th>Directive</th><th>Local Value</th><th>Master Value</th></tr>\n"), e_str("\nDirective => Local Value => Master Value\n"))),
            s_foreach(e_var("rows"), Some("key"), "row", vec![
                s_assign("name", e_cast(CastType::String, e_var("key"))),
                s_assign("local", e_call("__elephc_phpinfo_ini_text", vec![e_var("html"), e_var("name"), e_index(e_var("row"), e_str("local_value"))])),
                s_assign("master", e_call("__elephc_phpinfo_ini_text", vec![e_var("html"), e_var("name"), e_index(e_var("row"), e_str("global_value"))])),
                s_if(
                    e_var("html"),
                    vec![
                        s_synthetic(vec![
                            s_echo(e_str("<tr><td class=\"e\">")),
                            s_echo(e_var("name")),
                            s_echo(e_str("</td><td class=\"v\">")),
                            s_echo(e_var("local")),
                            s_echo(e_str("</td><td class=\"v\">")),
                            s_echo(e_var("master")),
                            s_echo(e_str("</td></tr>\n")),
                        ]),
                    ],
                    vec![],
                    Some(vec![
                    s_synthetic(vec![
                        s_echo(e_var("name")),
                        s_echo(e_str(" => ")),
                        s_echo(e_var("local")),
                        s_echo(e_str(" => ")),
                        s_echo(e_var("master")),
                        s_echo(e_str("\n")),
                    ]),
                ]),
                ),
            ]),
            s_if(
                e_var("html"),
                vec![
                    s_echo(e_str("</table>\n")),
                ],
                vec![],
                None,
            ),
        ])
        .build()
}

/// `__elephc_phpinfo_variables`: The rows of one superglobal.
fn decl_fn_elephc_phpinfo_variables() -> Stmt {
    function("__elephc_phpinfo_variables")
        .param("html", TypeExpr::Bool)
        .param("array", TypeExpr::Str)
        .param("values", t_array())
        .keep_unread_params()
        .returns(TypeExpr::Void)
        .body(vec![
            s_foreach(e_var("values"), Some("key"), "value", vec![
                s_assign("name", e_cast(CastType::String, e_var("key"))),
                s_if(
                    e_call("is_array", vec![e_var("value")]),
                    vec![
                        s_assign("text", e_call("print_r", vec![e_var("value"), e_bool(true)])),
                        s_assign("shown", e_ternary(e_var("html"), e_binop(e_binop(e_str("<pre>"), BinOp::Concat, e_call("htmlspecialchars", vec![e_var("text"), e_int(3), e_str("UTF-8")])), BinOp::Concat, e_str("</pre>")), e_var("text"))),
                    ],
                    vec![],
                    Some(vec![
                    s_assign("text", e_cast(CastType::String, e_var("value"))),
                    s_assign("shown", e_ternary(e_var("html"), e_ternary(e_binop(e_var("text"), BinOp::StrictEq, e_str("")), e_str("<i>no value</i>"), e_call("htmlspecialchars", vec![e_var("text"), e_int(3), e_str("UTF-8")])), e_var("text"))),
                ]),
                ),
                s_if(
                    e_var("html"),
                    vec![
                        s_synthetic(vec![
                            s_echo(e_str("<tr><td class=\"e\">$")),
                            s_echo(e_var("array")),
                            s_echo(e_str("['")),
                            s_echo(e_call("htmlspecialchars", vec![e_var("name"), e_int(3), e_str("UTF-8")])),
                            s_echo(e_str("']</td><td class=\"v\">")),
                            s_echo(e_var("shown")),
                            s_echo(e_str("</td></tr>\n")),
                        ]),
                    ],
                    vec![],
                    Some(vec![
                    s_synthetic(vec![
                        s_echo(e_str("$")),
                        s_echo(e_var("array")),
                        s_echo(e_str("['")),
                        s_echo(e_var("name")),
                        s_echo(e_str("'] => ")),
                        s_echo(e_var("shown")),
                        s_echo(e_str("\n")),
                    ]),
                ]),
                ),
            ]),
        ])
        .build()
}

/// `__elephc_phpinfo_rule`: The separator php prints before the configuration and the credits.
fn decl_fn_elephc_phpinfo_rule() -> Stmt {
    function("__elephc_phpinfo_rule")
        .param("html", TypeExpr::Bool)
        .returns(TypeExpr::Void)
        .body(vec![
            s_echo(e_ternary(e_var("html"), e_str("<hr />\n"), e_str("\n\n _______________________________________________________________________\n\n"))),
        ])
        .build()
}

/// `__elephc_phpinfo_pairs`: The header of a variables table.
fn decl_fn_elephc_phpinfo_pairs() -> Stmt {
    function("__elephc_phpinfo_pairs")
        .param("html", TypeExpr::Bool)
        .returns(TypeExpr::Void)
        .body(vec![
            s_echo(e_ternary(e_var("html"), e_str("<table>\n<tr class=\"h\"><th>Variable</th><th>Value</th></tr>\n"), e_str("\nVariable => Value\n"))),
        ])
        .build()
}

/// `__elephc_phpinfo_modules`: Every loaded module with its description and directives, then those that describe nothing.
fn decl_fn_elephc_phpinfo_modules(modules: &str) -> Stmt {
    function("__elephc_phpinfo_modules")
        .param("html", TypeExpr::Bool)
        .param("sets", t_array())
        .returns(TypeExpr::Void)
        .body(vec![
            s_assign("described", e_array(vec![])),
            s_foreach(e_call("explode", vec![e_str("\n#"), e_str(modules)]), None, "block", vec![
                s_assign("cut", e_call("strpos", vec![e_var("block"), e_str("\n")])),
                s_if(
                    e_binop(e_var("cut"), BinOp::StrictNotEq, e_bool(false)),
                    vec![
                        s_array_assign("described", e_call("substr", vec![e_var("block"), e_int(0), e_var("cut")]), e_call("substr", vec![e_var("block"), e_binop(e_var("cut"), BinOp::Add, e_int(1))])),
                    ],
                    vec![],
                    None,
                ),
            ]),
            s_assign("bare", e_array(vec![])),
            s_foreach(e_var("sets"), Some("key"), "rows", vec![
                s_assign("name", e_cast(CastType::String, e_var("key"))),
                s_assign("lines", e_cast(CastType::String, e_null_coalesce(e_index(e_var("described"), e_var("name")), e_str("")))),
                s_if(
                    e_binop(e_var("lines"), BinOp::StrictEq, e_str("")),
                    vec![
                        s_array_push("bare", e_var("name")),
                        s_continue(1),
                    ],
                    vec![],
                    None,
                ),
                s_if(
                    e_var("html"),
                    vec![
                        s_assign("anchor", e_call("strtolower", vec![e_call("urlencode", vec![e_var("name")])])),
                        s_synthetic(vec![
                            s_echo(e_str("<h2><a name=\"module_")),
                            s_echo(e_var("anchor")),
                            s_echo(e_str("\" href=\"#module_")),
                            s_echo(e_var("anchor")),
                            s_echo(e_str("\">")),
                            s_echo(e_var("name")),
                            s_echo(e_str("</a></h2>\n")),
                        ]),
                    ],
                    vec![],
                    Some(vec![
                    s_synthetic(vec![
                        s_echo(e_str("\n")),
                        s_echo(e_var("name")),
                        s_echo(e_str("\n")),
                    ]),
                ]),
                ),
                s_if(
                    e_binop(e_var("name"), BinOp::StrictEq, e_str("curl")),
                    vec![
                        s_assign("lines", e_call("__elephc_phpinfo_curl_lines", vec![e_var("lines")])),
                    ],
                    vec![
                    (e_binop(e_var("name"), BinOp::StrictEq, e_str("date")), vec![
                        s_assign("lines", e_binop(e_var("lines"), BinOp::Concat, e_binop(e_str("\nDefault timezone => "), BinOp::Concat, e_call("date_default_timezone_get", vec![])))),
                    ]),
                    (e_binop(e_var("name"), BinOp::StrictEq, e_str("standard")), vec![
                        s_assign("lines", e_binop(e_var("lines"), BinOp::Concat, e_binop(e_str("\nPath to sendmail => "), BinOp::Concat, e_cast(CastType::String, e_call("ini_get", vec![e_str("sendmail_path")]))))),
                    ]),
                ],
                    None,
                ),
                s_expr(e_call("__elephc_phpinfo_lines", vec![e_var("html"), e_var("lines")])),
                s_expr(e_call("__elephc_phpinfo_ini", vec![e_var("html"), e_var("rows")])),
            ]),
            s_expr(e_call("__elephc_phpinfo_section", vec![e_var("html"), e_str("Additional Modules")])),
            s_echo(e_ternary(e_var("html"), e_str("<table>\n<tr class=\"h\"><th>Module Name</th></tr>\n"), e_str("\nModule Name\n"))),
            s_foreach(e_var("bare"), None, "name", vec![
                s_echo(e_ternary(e_var("html"), e_binop(e_binop(e_str("<tr><td class=\"v\">"), BinOp::Concat, e_var("name")), BinOp::Concat, e_str("</td></tr>\n")), e_binop(e_var("name"), BinOp::Concat, e_str("\n")))),
            ]),
            s_if(
                e_var("html"),
                vec![
                    s_echo(e_str("</table>\n")),
                ],
                vec![],
                None,
            ),
        ])
        .build()
}

/// `__elephc_phpinfo_configuration`: The directives of each loaded module, by module name in php's order; what no other module claims is Core's.
fn decl_fn_elephc_phpinfo_configuration() -> Stmt {
    function("__elephc_phpinfo_configuration")
        .returns(t_array())
        .body(vec![
            s_assign("rest", e_call("ini_get_all", vec![e_null(), e_bool(true)])),
            s_if(
                e_not(e_call("is_array", vec![e_var("rest")])),
                vec![
                    s_assign("rest", e_array(vec![])),
                ],
                vec![],
                None,
            ),
            s_assign("modules", e_call("get_loaded_extensions", vec![])),
            s_expr(e_call("usort", vec![e_var("modules"), e_str("strcasecmp")])),
            s_assign("sets", e_array(vec![])),
            s_foreach(e_var("modules"), None, "module", vec![
                s_array_assign("sets", e_cast(CastType::String, e_var("module")), e_array(vec![])),
            ]),
            s_foreach(e_call("array_merge", vec![e_var("modules"), e_array(vec![e_str("session"), e_str("pcre"), e_str("filter"), e_str("date"), e_str("standard"), e_str("mbstring")])]), None, "module", vec![
                s_assign("name", e_cast(CastType::String, e_var("module"))),
                s_if(
                    e_binop(e_var("name"), BinOp::StrictEq, e_str("Core")),
                    vec![
                        s_continue(1),
                    ],
                    vec![],
                    None,
                ),
                s_assign("rows", e_call("ini_get_all", vec![e_call("strtolower", vec![e_var("name")]), e_bool(true)])),
                s_if(
                    e_not(e_call("is_array", vec![e_var("rows")])),
                    vec![
                        s_continue(1),
                    ],
                    vec![],
                    None,
                ),
                s_foreach(e_var("rows"), Some("key"), "row", vec![
                    s_expr(e_call("unset", vec![e_index(e_var("rest"), e_cast(CastType::String, e_var("key")))])),
                ]),
                s_if(
                    e_call("isset", vec![e_index(e_var("sets"), e_var("name"))]),
                    vec![
                        s_array_assign("sets", e_var("name"), e_var("rows")),
                    ],
                    vec![],
                    None,
                ),
            ]),
            s_array_assign("sets", e_str("Core"), e_var("rest")),
            s_return(e_var("sets")),
        ])
        .build()
}

/// `__elephc_phpinfo`: prints the page or the text and returns true.
fn decl_fn_elephc_phpinfo(web: bool, head: &str, zend: &str, general: &str) -> Stmt {
    function("__elephc_phpinfo")
        .param("flags", TypeExpr::Int)
        .returns(TypeExpr::Bool)
        .body(vec![
            s_assign("html", e_bool(web)),
            s_if(
                e_var("html"),
                vec![
                    s_echo(e_str(head)),
                ],
                vec![],
                Some(vec![
                s_echo(e_str("phpinfo()\n")),
            ]),
            ),
            s_if(
                e_binop(e_binop(e_var("flags"), BinOp::BitAnd, e_int(1)), BinOp::StrictNotEq, e_int(0)),
                vec![
                    s_if(
                        e_var("html"),
                        vec![
                            s_synthetic(vec![
                                s_echo(e_str("<table>\n<tr class=\"h\"><td>\n<h1 class=\"p\">PHP Version ")),
                                s_echo(e_const("PHP_VERSION")),
                                s_echo(e_str("</h1>\n</td></tr>\n</table>\n")),
                            ]),
                        ],
                        vec![],
                        Some(vec![
                        s_synthetic(vec![
                            s_echo(e_str("PHP Version => ")),
                            s_echo(e_const("PHP_VERSION")),
                            s_echo(e_str("\n")),
                        ]),
                    ]),
                    ),
                    s_assign("lines", e_binop(e_binop(e_binop(e_str("System => "), BinOp::Concat, e_call("php_uname", vec![])), BinOp::Concat, e_str("\n")), BinOp::Concat, e_str(general))),
                    s_if(
                        e_var("html"),
                        vec![
                            s_expr(e_call("__elephc_phpinfo_lines", vec![e_bool(true), e_binop(e_binop(e_binop(e_binop(e_binop(e_binop(e_var("lines"), BinOp::Concat, e_str("\nRegistered PHP Streams => ")), BinOp::Concat, e_call("implode", vec![e_str(", "), e_call("stream_get_wrappers", vec![])])), BinOp::Concat, e_str("\nRegistered Stream Socket Transports => ")), BinOp::Concat, e_call("implode", vec![e_str(", "), e_call("stream_get_transports", vec![])])), BinOp::Concat, e_str("\nRegistered Stream Filters => ")), BinOp::Concat, e_call("implode", vec![e_str(", "), e_call("stream_get_filters", vec![])]))])),
                        ],
                        vec![],
                        Some(vec![
                        s_expr(e_call("__elephc_phpinfo_lines", vec![e_bool(false), e_var("lines")])),
                        s_synthetic(vec![
                            s_echo(e_str("\nRegistered PHP Streams => ")),
                            s_echo(e_call("implode", vec![e_str(", "), e_call("stream_get_wrappers", vec![])])),
                        ]),
                        s_synthetic(vec![
                            s_echo(e_str("\nRegistered Stream Socket Transports => ")),
                            s_echo(e_call("implode", vec![e_str(", "), e_call("stream_get_transports", vec![])])),
                        ]),
                        s_synthetic(vec![
                            s_echo(e_str("\nRegistered Stream Filters => ")),
                            s_echo(e_call("implode", vec![e_str(", "), e_call("stream_get_filters", vec![])])),
                        ]),
                        s_echo(e_str("\n")),
                    ]),
                    ),
                    s_if(
                        e_var("html"),
                        vec![
                            s_synthetic(vec![
                                s_echo(e_str("<table>\n<tr class=\"v\"><td>\nThis program makes use of the Zend Scripting Language Engine:<br />")),
                                s_echo(engine(zend)),
                                s_echo(e_str("</td></tr>\n</table>\n")),
                            ]),
                        ],
                        vec![],
                        Some(vec![
                        s_synthetic(vec![
                            s_echo(e_str("\nThis program makes use of the Zend Scripting Language Engine:\n")),
                            s_echo(engine(zend)),
                        ]),
                    ]),
                    ),
                ],
                vec![],
                None,
            ),
            s_if(
                e_binop(e_binop(e_var("flags"), BinOp::BitAnd, e_int(12)), BinOp::StrictNotEq, e_int(0)),
                vec![
                    s_assign("sets", e_call("__elephc_phpinfo_configuration", vec![])),
                    s_if(
                        e_binop(e_binop(e_var("flags"), BinOp::BitAnd, e_int(4)), BinOp::StrictNotEq, e_int(0)),
                        vec![
                            s_expr(e_call("__elephc_phpinfo_rule", vec![e_var("html")])),
                            s_echo(e_ternary(e_var("html"), e_str("<h1>Configuration</h1>\n"), e_str("\nConfiguration\n"))),
                            s_if(
                                e_binop(e_binop(e_var("flags"), BinOp::BitAnd, e_int(8)), BinOp::StrictEq, e_int(0)),
                                vec![
                                    s_expr(e_call("__elephc_phpinfo_section", vec![e_var("html"), e_str("PHP Core")])),
                                    s_expr(e_call("__elephc_phpinfo_ini", vec![e_var("html"), e_index(e_var("sets"), e_str("Core"))])),
                                ],
                                vec![],
                                None,
                            ),
                        ],
                        vec![],
                        None,
                    ),
                    s_if(
                        e_binop(e_binop(e_var("flags"), BinOp::BitAnd, e_int(8)), BinOp::StrictNotEq, e_int(0)),
                        vec![
                            s_expr(e_call("__elephc_phpinfo_modules", vec![e_var("html"), e_var("sets")])),
                        ],
                        vec![],
                        None,
                    ),
                ],
                vec![],
                None,
            ),
            s_if(
                e_binop(e_binop(e_var("flags"), BinOp::BitAnd, e_int(16)), BinOp::StrictNotEq, e_int(0)),
                vec![
                    s_expr(e_call("__elephc_phpinfo_section", vec![e_var("html"), e_str("Environment")])),
                    s_expr(e_call("__elephc_phpinfo_pairs", vec![e_var("html")])),
                    s_foreach(e_call("getenv", vec![]), Some("name"), "value", vec![
                        s_expr(e_call("__elephc_phpinfo_row", vec![e_var("html"), e_cast(CastType::String, e_var("name")), e_cast(CastType::String, e_var("value"))])),
                    ]),
                    s_if(
                        e_var("html"),
                        vec![
                            s_echo(e_str("</table>\n")),
                        ],
                        vec![],
                        None,
                    ),
                ],
                vec![],
                None,
            ),
            s_if(
                e_binop(e_binop(e_var("flags"), BinOp::BitAnd, e_int(32)), BinOp::StrictNotEq, e_int(0)),
                vec![
                    s_expr(e_call("__elephc_phpinfo_section", vec![e_var("html"), e_str("PHP Variables")])),
                    s_expr(e_call("__elephc_phpinfo_pairs", vec![e_var("html")])),
                    s_expr(e_call("__elephc_phpinfo_variables", vec![e_var("html"), e_str("_REQUEST"), e_var("_REQUEST")])),
                    s_expr(e_call("__elephc_phpinfo_variables", vec![e_var("html"), e_str("_GET"), e_var("_GET")])),
                    s_expr(e_call("__elephc_phpinfo_variables", vec![e_var("html"), e_str("_POST"), e_var("_POST")])),
                    s_expr(e_call("__elephc_phpinfo_variables", vec![e_var("html"), e_str("_FILES"), e_var("_FILES")])),
                    s_expr(e_call("__elephc_phpinfo_variables", vec![e_var("html"), e_str("_COOKIE"), e_var("_COOKIE")])),
                    s_expr(e_call("__elephc_phpinfo_variables", vec![e_var("html"), e_str("_SERVER"), e_var("_SERVER")])),
                    s_expr(e_call("__elephc_phpinfo_variables", vec![e_var("html"), e_str("_ENV"), e_var("_ENV")])),
                    s_if(
                        e_var("html"),
                        vec![
                            s_echo(e_str("</table>\n")),
                        ],
                        vec![],
                        None,
                    ),
                ],
                vec![],
                None,
            ),
            s_if(
                e_binop(e_binop(e_var("flags"), BinOp::BitAnd, e_int(2)), BinOp::StrictNotEq, e_int(0)),
                vec![
                    s_expr(e_call("__elephc_phpinfo_rule", vec![e_var("html")])),
                    s_echo(e_ternary(e_var("html"), e_str("<h1>PHP Credits</h1>\n"), e_str("PHP Credits\n"))),
                    s_expr(e_call("__elephc_phpinfo_lines", vec![e_var("html"), e_str(CREDITS)])),
                ],
                vec![],
                None,
            ),
            s_if(
                e_binop(e_binop(e_var("flags"), BinOp::BitAnd, e_int(64)), BinOp::StrictNotEq, e_int(0)),
                vec![
                    s_if(
                        e_var("html"),
                        vec![
                            s_expr(e_call("__elephc_phpinfo_section", vec![e_bool(true), e_str("PHP License")])),
                            s_synthetic(vec![
                                s_echo(e_str("<table>\n<tr class=\"v\"><td>\n")),
                                s_echo(e_str(&license(true))),
                                s_echo(e_str("</td></tr>\n</table>\n")),
                            ]),
                        ],
                        vec![],
                        Some(vec![
                        s_synthetic(vec![
                            s_echo(e_str("\nPHP License\n")),
                            s_echo(e_str(&license(false))),
                        ]),
                    ]),
                    ),
                ],
                vec![],
                None,
            ),
            s_if(
                e_var("html"),
                vec![
                    s_echo(e_str("</div></body></html>")),
                ],
                vec![],
                None,
            ),
            s_return(e_bool(true)),
        ])
        .build()
}

/// `__elephc_phpinfo_curl_lines`: Adds what the linked libcurl says about itself to the module's rows.
fn decl_fn_elephc_phpinfo_curl_lines() -> Stmt {
    function("__elephc_phpinfo_curl_lines")
        .param("lines", TypeExpr::Str)
        .returns(TypeExpr::Str)
        .body(vec![
            s_assign("info", e_call("curl_version", vec![])),
            s_if(
                e_not(e_call("is_array", vec![e_var("info")])),
                vec![
                    s_return(e_var("lines")),
                ],
                vec![],
                None,
            ),
            s_assign("lines", e_binop(e_var("lines"), BinOp::Concat, e_binop(e_str("\ncURL Information => "), BinOp::Concat, e_cast(CastType::String, e_index(e_var("info"), e_str("version")))))),
            s_assign("lines", e_binop(e_var("lines"), BinOp::Concat, e_binop(e_str("\nAge => "), BinOp::Concat, e_cast(CastType::String, e_index(e_var("info"), e_str("age")))))),
            s_assign("features", e_null_coalesce(e_index(e_var("info"), e_str("feature_list")), e_array(vec![]))),
            s_if(
                e_call("is_array", vec![e_var("features")]),
                vec![
                    s_assign("lines", e_binop(e_var("lines"), BinOp::Concat, e_str("\nFeatures"))),
                    s_foreach(e_var("features"), Some("name"), "value", vec![
                        s_assign("lines", e_binop(e_var("lines"), BinOp::Concat, e_binop(e_binop(e_binop(e_str("\n"), BinOp::Concat, e_cast(CastType::String, e_var("name"))), BinOp::Concat, e_str(" => ")), BinOp::Concat, e_ternary(e_var("value"), e_str("Yes"), e_str("No"))))),
                    ]),
                ],
                vec![],
                None,
            ),
            s_assign("protocols", e_null_coalesce(e_index(e_var("info"), e_str("protocols")), e_array(vec![]))),
            s_if(
                e_call("is_array", vec![e_var("protocols")]),
                vec![
                    s_assign("lines", e_binop(e_var("lines"), BinOp::Concat, e_binop(e_str("\nProtocols => "), BinOp::Concat, e_call("implode", vec![e_str(", "), e_var("protocols")])))),
                ],
                vec![],
                None,
            ),
            s_assign("lines", e_binop(e_var("lines"), BinOp::Concat, e_binop(e_str("\nHost => "), BinOp::Concat, e_cast(CastType::String, e_index(e_var("info"), e_str("host")))))),
            s_foreach(e_array_assoc(vec![(e_str("SSL Version"), e_str("ssl_version")), (e_str("ZLib Version"), e_str("libz_version")), (e_str("libSSH Version"), e_str("libssh_version"))]), Some("label"), "key", vec![
                s_assign("text", e_cast(CastType::String, e_null_coalesce(e_index(e_var("info"), e_var("key")), e_str("")))),
                s_if(
                    e_binop(e_var("text"), BinOp::StrictNotEq, e_str("")),
                    vec![
                        s_assign("lines", e_binop(e_var("lines"), BinOp::Concat, e_binop(e_binop(e_binop(e_str("\n"), BinOp::Concat, e_var("label")), BinOp::Concat, e_str(" => ")), BinOp::Concat, e_var("text")))),
                    ],
                    vec![],
                    None,
                ),
            ]),
            s_return(e_var("lines")),
        ])
        .build()
}
