//! Purpose:
//! Verifies that engine state a request changes (error_reporting, umask, cwd) does not leak into
//! the next request of a persistent application worker: each request starts from the boot values,
//! as it would in a fresh php-fpm worker.
//!
//! Called from:
//! - The application modules in `tests/web_tests.rs`.
//!
//! Key details:
//! - One worker serves every request, so any leak is observed by the following request.

use super::*;

/// Compiles an application that reports its state on `/state` and mutates it on `/mutate`.
fn state_binary(dir: &Path, stem: &str, mutate: &str, report: &str) -> PathBuf {
    let source = format!(r#"<?php
class StateApplication implements Elephc\Web\WorkerApplication {{
    public function handle(Elephc\Web\Request $request): void {{
        if ($request->path === '/mutate') {{ {mutate} echo 'mutated'; return; }}
        echo {report};
    }}
    public function shutdown(): void {{}}
}}
Elephc\Web\Worker::register(new StateApplication());
"#);
    compile_web_with_flags(dir, &source, stem, &["--web-lifecycle=application"])
}

/// Runs state / mutate / state on one worker and asserts the two reports are identical.
fn assert_state_restored(stem: &str, mutate: &str, report: &str) {
    let dir = make_test_dir(&format!("web_app_state_{stem}"));
    let binary = state_binary(&dir, stem, mutate, report);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let body = |path: &str| raw_response_body(&http_get(&addr, path)).trim().to_owned();
    let before = body("/state");
    assert_eq!(body("/mutate"), "mutated");
    let after = body("/state");
    assert_eq!(before, after, "{stem}: the next request must see the boot value");
}

/// `error_reporting()` returns to its boot mask.
#[test]
fn web_application_request_restores_error_reporting() {
    assert_state_restored("errrep", "error_reporting(E_ERROR);", "error_reporting()");
}

/// `umask()` returns to its boot value.
#[test]
fn web_application_request_restores_umask() {
    assert_state_restored("umask", "umask(0077);", "umask()");
}

/// The working directory returns to its boot value.
#[test]
fn web_application_request_restores_cwd() {
    assert_state_restored("cwd", "chdir('/');", "getcwd()");
}

/// The default timezone returns to its boot identifier.
#[test]
fn web_application_request_restores_default_timezone() {
    assert_state_restored("tz", "date_default_timezone_set('Asia/Tokyo');", "date_default_timezone_get() . date('H:i', 0)");
}

/// An error handler and an exception handler a request registers are gone for the next request.
#[test]
fn web_application_request_restores_handler_stacks() {
    assert_state_restored(
        "handlers",
        "set_error_handler(fn() => true); set_exception_handler(fn() => null);",
        "var_export(set_error_handler(fn() => true) === null, true) . var_export(set_exception_handler(fn() => null) === null, true)",
    );
}

/// Handlers registered during the bootstrap survive: the request's own registrations unwind to them.
#[test]
fn web_application_request_unwinds_to_the_boot_handler() {
    let dir = make_test_dir("web_app_state_boot_handler");
    let source = r#"<?php
class BootHandlerApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        if ($request->path === '/mutate') { set_error_handler(fn() => false); set_error_handler(fn() => false); echo 'mutated'; return; }
        $current = set_error_handler(fn() => false);
        restore_error_handler();
        echo $current instanceof Closure ? 'boot-handler' : 'none';
    }
    public function shutdown(): void {}
}
set_error_handler(static fn() => true);
Elephc\Web\Worker::register(new BootHandlerApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "boot_handler", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let body = |path: &str| raw_response_body(&http_get(&addr, path)).trim().to_owned();
    assert_eq!(body("/state"), "boot-handler");
    assert_eq!(body("/mutate"), "mutated");
    assert_eq!(body("/state"), "boot-handler");
}
