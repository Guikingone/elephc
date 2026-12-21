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
