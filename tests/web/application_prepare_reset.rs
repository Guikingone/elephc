//! Purpose:
//! Per-request prepare steps in application mode: state written in request N never reaches N+1.
//!
//! Called from:
//! - The application module in `tests/web.rs` through Rust's integration test harness.
//!
//! Key details:
//! - One worker serves every request, so any leak is visible in the next response.
//! - The mbstring reset only rebuilds state a request wrote; these requests alternate writers and
//!   readers so both the dirty and the untouched path run in order.

use super::*;

/// `mb_internal_encoding`, `mbstring.language`, mb_regex_encoding and `ini_set` writes of one
/// request are gone in the next, and a request that wrote nothing keeps seeing the defaults.
#[test]
fn web_application_mbstring_and_ini_writes_do_not_cross_requests() {
    let dir = make_test_dir("web_application_prepare_reset");
    let source = r#"<?php
class Application implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        $before = mb_internal_encoding() . '/' . ini_get('mbstring.language') . '/' . mb_regex_encoding()
            . '/' . ini_get('max_input_vars') . '/' . ini_get('max_input_nesting_level');
        if ($request->path === '/write') {
            mb_internal_encoding('ISO-8859-1');
            mb_regex_encoding('ASCII');
            ini_set('mbstring.language', 'Japanese');
            echo $before, '>', mb_internal_encoding(), '/', ini_get('mbstring.language'), '/', mb_regex_encoding();
            return;
        }
        echo $before;
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new Application());
"#;
    let binary = compile_web_with_flags(&dir, source, "prepare_reset", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    let defaults = "UTF-8/neutral/UTF-8/1000/64";
    for round in 0..3 {
        for path in ["/", "/", "/write", "/", "/"] {
            let response = http_get(&addr, path);
            let body = raw_response_body(&response);
            let expected = if path == "/write" {
                format!("{defaults}>ISO-8859-1/Japanese/ASCII")
            } else {
                defaults.to_owned()
            };
            assert_eq!(body, expected, "round {round} {path}: {response}");
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

/// The `max_input_vars` limit is handed to the bridge once per worker, yet bounds every request.
#[test]
fn web_application_input_limit_applies_to_every_request() {
    let dir = make_test_dir("web_application_input_limit");
    let source = r#"<?php
class Application implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void { echo count($_GET); }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new Application());
"#;
    let binary = compile_web_with_flags(
        &dir, source, "input_limit", &["--web-lifecycle=application", "--ini", "max_input_vars=2"],
    );
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    for round in 0..4 {
        let response = http_get(&addr, "/?a=1&b=2&c=3&d=4");
        assert_eq!(raw_response_body(&response), "2", "request {round}: {response}");
    }
    fs::remove_dir_all(dir).unwrap();
}
