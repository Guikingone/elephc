//! Purpose:
//! Separates application bootstrap from the per-request web prelude and typed dispatch.
//!
//! Called from:
//! - `crate::pipeline::compile()` before and after name resolution.
//!
//! Key details:
//! - The original top level remains the bootstrap, preserving its PHP global scope.
//! - Portable contracts contain no native API; native calls live in the adapter.
//! - Exception boundaries surround generated callbacks before they enter Rust.
//! - Request environment population follows source/autoload demand; bootstrap keeps its full copy.

use crate::parser::ast::{CType, Expr, ExprKind, Program, Stmt, StmtKind};
use crate::synthetic_class::{
    e_bool, e_call, e_int, e_not, e_static_call, e_str, e_var, extern_fn, function, s_array_assign, s_assign, s_expr, s_if, s_static,
};
use super::PhpVersion;

/// Names of the three generated no-argument C-compatible lifecycle callbacks.
pub(crate) const READY: &str = "__elephc_web_application_ready";
pub(crate) const REQUEST: &str = "__elephc_web_application_request";
pub(crate) const SHUTDOWN: &str = "__elephc_web_application_shutdown";
/// Hook the runtime's process-exit tail calls when a PHP fatal error ends a request: it marks the
/// request fatal and raises the request-ending unwind, so the response is still sent.
pub(crate) const FATAL: &str = "__elephc_web_application_fatal";
/// Prints php's uncaught-exception report for the request's escaping Throwable. The request's
/// exit landing calls it with the exception in the first argument register, before the `500`.
pub(crate) const REPORT_UNCAUGHT: &str = "__elephc_web_application_report_uncaught";
/// Roots the ordinary PHP options update called by the native four-argument adapter.
pub(crate) const CONTEXT_OPTION: &str = "__elephc_web_application_context_option";

/// Ordinary PHP contract shared with interpreter-specific entry points.
pub(crate) const CONTRACT_SOURCE: &str = include_str!("application/contract.php");
/// Native adapter source, also consumed directly by the prelude signature audit.
pub(crate) const ADAPTER_SOURCE: &str = include_str!("application/adapter.php");

mod ini_journal;
#[cfg(test)]
mod tests;

/// Parses only repository-owned ordinary PHP contracts and adapter declarations.
pub(crate) fn declarations() -> Program {
    let mut program = Vec::new();
    for source in [CONTRACT_SOURCE, ADAPTER_SOURCE] {
        let tokens = crate::lexer::tokenize(source).expect("valid application prelude tokens");
        // A repository-owned prelude: it must not record parameter lines over the entry's.
        let parsed = crate::parser::stmt::params::without_recording_param_lines(|| {
            crate::parser::parse(&tokens)
        });
        program.extend(parsed.expect("valid application prelude"));
    }
    report_uncaught_in_request_catch(&mut program);
    program
}

/// Makes the request function's catch-all print php's uncaught-exception report before the
/// `500`: the adapter's `catch (\Throwable)` is parsed text, so the variable and the call are
/// added to its AST here.
fn report_uncaught_in_request_catch(program: &mut [Stmt]) {
    for statement in program {
        match &mut statement.kind {
            StmtKind::FunctionDecl { name, body, .. } if name == REQUEST => {
                for inner in body {
                    let StmtKind::Try { catches, .. } = &mut inner.kind else { continue };
                    let Some(first) = catches.first_mut() else { continue };
                    first.variable = Some("__elephc_request_exc".to_string());
                    first.body.insert(0, s_expr(e_call(REPORT_UNCAUGHT, vec![e_var("__elephc_request_exc")])));
                }
            }
            StmtKind::Synthetic(inner) => report_uncaught_in_request_catch(inner),
            StmtKind::NamespaceBlock { body, .. } => report_uncaught_in_request_catch(body),
            _ => {}
        }
    }
}

/// Installs declarations and moves request preparation into its own ordinary PHP function.
pub fn inject(
    program: Program,
    version: PhpVersion,
    ini: &[(String, String)],
    entry_path: &std::path::Path,
    inventory: &mut crate::optimize::reachability::PreludeInventory,
    preload: Option<&std::path::Path>,
) -> Program {
    inject_with_autoload_usage(program, version, ini, entry_path, inventory, preload, false, false)
}

/// Installs application callbacks while retaining environment observers discovered by autoload.
pub(crate) fn inject_with_autoload_usage(
    program: Program,
    version: PhpVersion,
    ini: &[(String, String)],
    entry_path: &std::path::Path,
    inventory: &mut crate::optimize::reachability::PreludeInventory,
    preload: Option<&std::path::Path>,
    autoload_observes_environment: bool,
    autoload_observes_request: bool,
) -> Program {
    crate::compiler_stack::with_compiler_stack(|| inject_on_compiler_stack(
        program,
        version,
        ini,
        entry_path,
        inventory,
        preload,
        autoload_observes_environment,
        autoload_observes_request,
    ))
}

/// Performs recursive usage scans with the same compiler stack budget as the request prelude.
fn inject_on_compiler_stack(
    program: Program,
    version: PhpVersion,
    ini: &[(String, String)],
    entry_path: &std::path::Path,
    inventory: &mut crate::optimize::reachability::PreludeInventory,
    preload: Option<&std::path::Path>,
    autoload_observes_environment: bool,
    autoload_observes_request: bool,
) -> Program {
    let program = super::lift_preload_to_startup(program, preload);
    let usage = super::usage::collect_environment(&program);
    let superglobals = super::superglobal_needs(&program, &usage);
    // Without `E` in `variables_order`, php leaves `$_ENV` empty whatever the program reads.
    let populate_environment = (autoload_observes_environment || superglobals.env)
        && crate::superglobals::env_in_variables_order(ini);
    let populate_request = autoload_observes_request || superglobals.request;
    let needs_callable_session_handler = usage.references("session_set_save_handler")
        || usage.dynamic_function_call;
    let mut declarations_only = Vec::new();
    let mut prepare = Vec::new();
    // The request bootstrap spells `$_SERVER['SCRIPT_FILENAME']` and friends with `__FILE__` /
    // `__DIR__`, introduced after the per-file magic-constant pass: resolve them against the entry.
    let request_declarations = crate::magic_constants::substitute_file_constants(
        super::build::web_declarations_with_environment(
            version,
            ini,
            populate_environment,
            populate_request,
        ),
        entry_path,
    );
    // A request must not leave its `ini_set()` / `ini_restore()` changes to the next one.
    let journals_ini = usage.references("ini_set")
        || usage.references("ini_alter")
        || usage.references("ini_restore")
        || usage.dynamic_function_call;
    let request_declarations = if journals_ini {
        ini_journal::rewrite(request_declarations)
    } else {
        request_declarations
    };
    for statement in request_declarations {
        if !needs_callable_session_handler && super::is_callable_session_handler_decl(&statement.kind) {
            continue;
        }
        if super::is_hoistable_decl(&statement.kind) { declarations_only.push(statement); }
        else if let Some(last) = input_limit_call(&statement) {
            // `max_input_vars` / `max_input_nesting_level` are php.ini-only (PHP_INI_PERDIR): no
            // request can change them. Reading them through `ini_get()` and handing them to the
            // bridge every request repeated a long directive dispatch for a constant, so the
            // hand-off runs on the worker's first request only.
            prepare.push(s_if(e_not(e_var(INPUT_LIMITS_READY)), vec![statement], vec![], None));
            if last { prepare.push(s_if(e_not(e_var(INPUT_LIMITS_READY)), vec![s_assign(INPUT_LIMITS_READY, e_bool(true))], vec![], None)); }
        }
        else { prepare.push(statement); }
    }
    if ini_journal::is_present(&declarations_only) {
        prepare.insert(0, s_expr(e_call(ini_journal::JOURNAL, vec![e_str(""), e_str("")])));
    }
    if program.iter().any(|stmt| crate::ast_usage::collect_stmt(stmt).dynamic_define) {
        // A request's `define($name, ...)` is forgotten with the request, as the literal-name
        // defines are: the table goes back to what the bootstrap left in it.
        prepare.insert(0, dynamic_constants_call(crate::dynamic_define_prelude::OP_RESTORE));
    }
    prepare.insert(0, s_static(INPUT_LIMITS_READY, e_bool(false)));
    inventory.record_program("web", &declarations_only);
    declarations_only.push(function("__elephc_web_prepare_request").body(prepare).build());
    declarations_only.extend(declarations());
    declarations_only.extend(crate::magic_constants::substitute_file_constants(vec![bootstrap_script_function()], entry_path));
    // Application workers prepare a fresh `$_GET`/`$_POST`/`$_COOKIE` for every request, so the
    // filter prelude's raw snapshots and `filter.default` results must be refreshed too. The
    // hook is always declared; its body calls the filter initializer only when that prelude was
    // injected, keeping non-filter applications free of the dependency.
    let filter_hook = if declares_filter_initializer(&program) {
        vec![s_expr(e_call(
            "__elephc_filter_initialize_request",
            vec![e_bool(true)],
        ))]
    } else {
        Vec::new()
    };
    declarations_only.push(
        function("__elephc_web_filter_request_hook")
            .body(filter_hook)
            .build(),
    );
    for name in [
        "elephc_web_application_cache_roots",
        "elephc_web_application_request_begin",
        "elephc_web_application_request_end",
        "elephc_web_application_shutdown_cleanup",
        "elephc_web_env_capture",
    ] {
        declarations_only.push(extern_fn(name, "elephc_web").returns(CType::Void).build());
    }
    declarations_only.push(extern_fn("elephc_web_application_phase", "elephc_web").returns(CType::Int).build());
    declarations_only.extend(fatal_declarations());
    declarations_only.push(report_uncaught_function());
    declarations_only.push(extern_fn("elephc_web_application_commit_bootstrap", "elephc_web").returns(CType::Void).build());
    declarations_only.extend(program);
    declarations_only
}

/// Declares the entry the runtime's fatal-error hook calls (`_web_fatal_unwind_slot`) and the
/// bridge function it needs: the request is marked as ended by a fatal error, then unwound like an
/// `exit()`, so it is answered and the worker recycles. Classic and application handlers share it.
pub(super) fn fatal_declarations() -> Vec<Stmt> {
    vec![
        extern_fn("elephc_web_fatal_begin", "elephc_web").returns(CType::Void).build(),
        function(FATAL)
            .returns(crate::parser::ast::TypeExpr::Void)
            .body(vec![
                s_expr(e_call("elephc_web_fatal_begin", vec![])),
                s_expr(e_call("exit", vec![e_int(255)])),
            ])
            .build(),
    ]
}

/// Builds `__elephc_web_application_bootstrap_script()`, which gives the bootstrap the script
/// description php-cli gives a run of the entry file (`SCRIPT_FILENAME`, `SCRIPT_NAME`, `PHP_SELF`,
/// `PATH_TRANSLATED` set to the entry, an empty `DOCUMENT_ROOT`). A bootstrap such as a runtime
/// loader that keys on `$_SERVER['SCRIPT_FILENAME']` otherwise sees no script and returns early.
/// The path is the `__FILE__` node, resolved against the entry by the caller.
fn bootstrap_script_function() -> Stmt {
    let file = || Expr::new(ExprKind::MagicConstant(crate::parser::ast::MagicConstant::File), crate::span::Span::dummy());
    let mut body: Vec<Stmt> = ["SCRIPT_FILENAME", "SCRIPT_NAME", "PHP_SELF", "PATH_TRANSLATED"]
        .into_iter()
        .map(|key| s_array_assign("_SERVER", e_str(key), file()))
        .collect();
    body.push(s_array_assign("_SERVER", e_str("DOCUMENT_ROOT"), e_str("")));
    function(BOOTSTRAP_SCRIPT).body(body).build()
}

/// Global function declaring the bootstrap's script description.
const BOOTSTRAP_SCRIPT: &str = "__elephc_web_application_bootstrap_script";

/// Builds the report text of `$__elephc_exc` in php's two layouts. With `html_errors` on, the
/// message and trace are escaped (`ENT_COMPAT`, as php's error callback does) and the category,
/// file and line are bold between `<br />` breaks.
fn uncaught_report_text(html: bool) -> Expr {
    use crate::parser::ast::CastType;
    use crate::synthetic_class::{e_cast, e_concat_all, e_const, e_method_call};
    let text = e_cast(CastType::String, e_var("__elephc_exc"));
    let file = e_method_call(e_var("__elephc_exc"), "getFile", vec![]);
    let line = e_method_call(e_var("__elephc_exc"), "getLine", vec![]);
    if !html {
        return e_concat_all(vec![
            e_str("\nFatal error: Uncaught "), text,
            e_str("\n  thrown in "), file,
            e_str(" on line "), line,
            e_str("\n"),
        ]);
    }
    e_concat_all(vec![
        e_str("<br />\n<b>Fatal error</b>:  "),
        e_call("htmlspecialchars", vec![
            e_concat_all(vec![e_str("Uncaught "), text, e_str("\n")]),
            e_const("ENT_COMPAT"),
        ]),
        e_str("  thrown in <b>"), file,
        e_str("</b> on line <b>"), line,
        e_str("</b><br />\n"),
    ])
}

/// Builds `__elephc_web_application_report_uncaught(\Throwable $e)`: php's "Fatal error: Uncaught"
/// report as php-fpm shows it, written into the response while `display_errors` is on and `E_ERROR`
/// is reported, and into the error log while `log_errors` is on. php-fpm sends `stderr` to the response too (only the CLI SAPIs have a separate
/// error stream there), and reads any other value as C's `atoi`. It never throws: the landing that calls it is the handler of last resort.
pub(super) fn report_uncaught_function() -> Stmt {
    use crate::parser::ast::{BinOp, CastType, TypeExpr};
    use crate::synthetic_class::{
        e_array, e_binop, e_cast, e_ternary, s_echo, s_try, t_class,
    };
    // `zend_ini_parse_bool`: the boolean spellings, else a nonzero leading number.
    let html_errors_on = e_binop(
        e_call("in_array", vec![
            e_var("__elephc_html"),
            e_array(["on", "yes", "true"].iter().map(|mode| e_str(mode)).collect()),
            e_bool(true),
        ]),
        BinOp::Or,
        e_binop(e_cast(CastType::Int, e_var("__elephc_html")), BinOp::NotEq, e_int(0)),
    );
    let displayed = e_binop(
        e_call("in_array", vec![
            e_var("__elephc_mode"),
            e_array(["on", "yes", "true", "stdout", "stderr"].iter().map(|mode| e_str(mode)).collect()),
            e_bool(true),
        ]),
        BinOp::Or,
        e_binop(e_cast(CastType::Int, e_var("__elephc_mode")), BinOp::NotEq, e_int(0)),
    );
    let reported = e_binop(
        e_binop(e_call("error_reporting", vec![]), BinOp::BitAnd, e_int(1)),
        BinOp::NotEq,
        e_int(0),
    );
    // `ini_get()` has no `log_errors` row; the configured value is the one `--ini` set.
    let log_mode = e_call("strtolower", vec![e_cast(CastType::String, e_call("get_cfg_var", vec![e_str("log_errors")]))]);
    let logged = e_binop(
        e_call("in_array", vec![
            log_mode.clone(),
            e_array(["on", "yes", "true"].iter().map(|mode| e_str(mode)).collect()),
            e_bool(true),
        ]),
        BinOp::Or,
        e_binop(e_cast(CastType::Int, log_mode), BinOp::NotEq, e_int(0)),
    );
    // What `log_errors` sends to the log whether or not the response shows the report.
    let log_line = crate::synthetic_class::e_concat_all(vec![
        e_str("PHP Fatal error:  Uncaught "), e_cast(CastType::String, e_var("__elephc_exc")),
        e_str("\n  thrown in "), crate::synthetic_class::e_method_call(e_var("__elephc_exc"), "getFile", vec![]),
        e_str(" on line "), crate::synthetic_class::e_method_call(e_var("__elephc_exc"), "getLine", vec![]),
    ]);
    function(REPORT_UNCAUGHT)
        .param("__elephc_exc", t_class("Throwable"))
        .returns(TypeExpr::Void)
        .body(vec![
            // An `exit()` and a fatal error unwind through the same catch: they are not reports.
            s_if(
                e_binop(e_call("elephc_web_exit_pending", vec![]), BinOp::NotEq, e_int(0)),
                vec![crate::synthetic_class::s_return_void()],
                vec![],
                None,
            ),
            s_try(
            vec![
                s_if(
                    e_binop(logged, BinOp::And, reported.clone()),
                    vec![s_expr(e_call("error_log", vec![log_line]))],
                    vec![],
                    None,
                ),
                s_assign("__elephc_mode", e_call("strtolower", vec![e_cast(CastType::String, e_call("ini_get", vec![e_str("display_errors")]))])),
                s_if(
                    e_binop(displayed, BinOp::And, reported),
                    vec![
                        s_assign("__elephc_html", e_call("strtolower", vec![e_cast(CastType::String, e_call("ini_get", vec![e_str("html_errors")]))])),
                        s_assign("__elephc_report", e_ternary(html_errors_on, uncaught_report_text(true), uncaught_report_text(false))),
                        s_echo(e_var("__elephc_report")),
                    ],
                    vec![],
                    None,
                ),
            ],
            vec![(vec!["\\Throwable"], Some("__elephc_failed"), vec![])],
            None,
        )])
        .build()
}

/// `__elephc_dynamic_constants(<op>, "", null);` as a statement.
fn dynamic_constants_call(op: i64) -> Stmt {
    s_expr(e_call(
        crate::dynamic_define_prelude::DYNAMIC_CONSTANTS_NAME,
        vec![e_int(op), e_str(""), crate::synthetic_class::e_null()],
    ))
}

/// Function-static flag: the input limits were already handed to the bridge by an earlier request.
const INPUT_LIMITS_READY: &str = "__elephc_input_limits_ready";

/// Returns `Some(is_last)` when `statement` is one of the two per-request input-limit hand-offs;
/// `is_last` marks the nesting one, which runs after `max_input_vars`.
fn input_limit_call(statement: &Stmt) -> Option<bool> {
    let StmtKind::ExprStmt(Expr { kind: ExprKind::FunctionCall { name, .. }, .. }) = &statement.kind else {
        return None;
    };
    match name.as_str().trim_start_matches('\\') {
        "elephc_web_input_limits" => Some(false),
        "elephc_web_input_nesting" => Some(true),
        _ => None,
    }
}

/// Returns whether the injected program declares the filter prelude's request initializer.
///
/// The web prelude is installed before name resolution and after the filter prelude, so the
/// declaration is still a top-level `FunctionDecl` (possibly inside a synthetic or namespace
/// wrapper). The hook must call it on every application request only when it exists.
fn declares_filter_initializer(program: &[Stmt]) -> bool {
    program.iter().any(|stmt| match &stmt.kind {
        StmtKind::FunctionDecl { name, .. } => name == "__elephc_filter_initialize_request",
        StmtKind::Synthetic(stmts) => declares_filter_initializer(stmts),
        _ => false,
    })
}

/// Adds a bootstrap commit and an exception boundary after namespace flattening.
pub fn wrap_bootstrap(program: Program) -> Program {
    let mut declarations = Vec::new();
    let mut executable = Vec::new();
    for statement in program {
        if super::is_hoistable_decl(&statement.kind) { declarations.push(statement); }
        else { executable.push(statement); }
    }
    let uses_dynamic_define = declarations
        .iter()
        .chain(executable.iter())
        .any(|stmt| crate::ast_usage::collect_stmt(stmt).dynamic_define);
    executable.insert(0, s_expr(e_static_call("Elephc\\Web\\Worker", "beginBootstrap", vec![])));
    executable.insert(0, s_expr(e_call(BOOTSTRAP_SCRIPT, vec![])));
    executable.insert(0, s_expr(e_call("__elephc_web_application_bootstrap_prepare", vec![])));
    if !crate::superglobals::env_in_variables_order(&crate::codegen_support::ini_overrides()) {
        // The adapter fills `$_ENV` from the environment; php leaves it empty without `E`.
        executable.insert(1, s_assign("_ENV", crate::synthetic_class::e_array(vec![])));
    }
    if super::handler_worker::is_injected(&declarations) {
        // A runner may already have committed (its `exit` skips this tail): the function is idempotent.
        executable.push(s_expr(e_call(super::handler_worker::COMMIT, vec![])));
    } else {
        executable.push(s_expr(e_call("elephc_web_application_commit_bootstrap", vec![])));
        if uses_dynamic_define {
            executable.push(dynamic_constants_call(crate::dynamic_define_prelude::OP_COMMIT));
        }
        executable.push(s_expr(e_static_call("Elephc\\Web\\Worker", "completeBootstrap", vec![])));
        executable.push(s_expr(e_call("elephc_web_application_cache_roots", vec![])));
        // Capture the boot-time process environment (entry `putenv()` calls included) as the
        // shared per-request template, so `__elephc_web_prepare_request` restores it
        // copy-on-write.
        if requests_observe_environment(&declarations) {
            executable.push(s_assign("_ENV", e_call(ENV_SNAPSHOT, vec![])));
        }
        executable.push(s_expr(e_call("elephc_web_env_capture", vec![])));
    }
    let mut wrapper: Stmt = crate::name_resolver::resolve(vec![super::web_wrap_stmt()])
        .expect("global application exception boundary").remove(0);
    let StmtKind::Try { try_body, catches, .. } = &mut wrapper.kind else { unreachable!() };
    catches[0].body = vec![s_expr(e_call("__elephc_web_application_bootstrap_failure", vec![e_var("__elephc_exc")]))];
    *try_body = executable;
    declarations.push(wrapper);
    declarations
}

/// Request-prelude function building `$_ENV` from the live process environment.
pub(crate) const ENV_SNAPSHOT: &str = "__elephc_web_env_snapshot";

/// Returns whether the request prelude declares the snapshot function (it always does).
#[cfg(test)]
pub(crate) fn declares_snapshot_function(program: &[Stmt]) -> bool {
    program.iter().any(|stmt| match &stmt.kind {
        StmtKind::FunctionDecl { name, .. } => name == ENV_SNAPSHOT,
        StmtKind::Synthetic(stmts) => declares_snapshot_function(stmts),
        _ => false,
    })
}

/// Returns whether the request helper builds `$_ENV` from the process environment, which is
/// what requests observing the environment need (and what the bootstrap must then snapshot).
///
/// The snapshot function is declared unconditionally by the request prelude, so its declaration
/// says nothing: only a reference from `__elephc_web_prepare_request` does. A worker whose
/// requests never observe `$_ENV` must not pay a second entrywise copy of the environment.
pub(crate) fn requests_observe_environment(program: &[Stmt]) -> bool {
    program.iter().any(|stmt| match &stmt.kind {
        StmtKind::FunctionDecl { name, body, .. } if name == "__elephc_web_prepare_request" => {
            crate::prelude_prune::usage::collect(body).references(ENV_SNAPSHOT)
        }
        StmtKind::Synthetic(stmts) => requests_observe_environment(stmts),
        _ => false,
    })
}
