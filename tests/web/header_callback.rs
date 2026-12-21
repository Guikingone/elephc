//! Purpose:
//! End-to-end tests for `header_register_callback()` in a `--web` handler: the callback runs
//! once, right before the response headers are committed, and can still edit them.
//!
//! Called from:
//! - `tests/web_tests.rs` through Rust's integration test harness.
//!
//! Key details:
//! - One router program serves every scenario by path; the expected statuses, headers and bodies
//!   were captured from `php -S` (php 8.5) running the same router.
//! - Every scenario is followed by `/nocb`, which proves a callback of the finished request does
//!   not leak into the next one on the same worker.

use super::*;

/// The router: each `case` is one php-verified scenario.
const HEADER_CALLBACK_ROUTER: &str = r#"<?php
$path = parse_url($_SERVER['REQUEST_URI'], PHP_URL_PATH);
switch ($path) {
    case '/cb': header_register_callback(function () { header('X-Cb: one'); }); echo "body"; break;
    case '/empty': header_register_callback(function () { header('X-Cb: empty'); http_response_code(202); }); break;
    case '/replace': header_register_callback(function () { header('X-Cb: first'); }); header_register_callback(function () { header('X-Cb: second'); }); echo "r"; break;
    case '/late': echo "a"; header_register_callback(function () { header('X-Cb: late'); }); echo "b"; break;
    case '/ob': ob_start(); header_register_callback(function () { header('X-Cb: ob'); }); echo "buffered"; ob_end_flush(); break;
    case '/upper': \HEADER_REGISTER_CALLBACK(function () { header('X-Cb: upper'); }); echo "u"; break;
    default: echo "plain";
}
"#;

/// One scenario: path, expected status line, the `x-cb` header value (empty when absent), body.
const CASES: &[(&str, &str, &str, &str)] = &[
    ("/cb", "200", "one", "body"),
    ("/empty", "202", "empty", ""),
    ("/replace", "200", "second", "r"),
    ("/late", "200", "", "ab"),
    ("/ob", "200", "ob", "buffered"),
    ("/upper", "200", "upper", "u"),
];

/// Returns the value of the `X-Cb` response header, lower-cased name match, or an empty string.
fn x_cb(response: &str) -> String {
    response
        .lines()
        .take_while(|line| !line.trim().is_empty())
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("x-cb").then(|| value.trim().to_string())
        })
        .unwrap_or_default()
}

/// Asserts every scenario against one running server, with a callback-free request after each.
fn assert_header_callback_cases(addr: &str, mode: &str) {
    for (path, status, header, body) in CASES {
        let response = http_get(addr, path);
        assert!(response.starts_with(&format!("HTTP/1.1 {status}")), "{mode} {path}: {response:?}");
        assert_eq!(x_cb(&response), *header, "{mode} {path}: header: {response:?}");
        assert_eq!(raw_response_body(&response), *body, "{mode} {path}: body: {response:?}");
        let next = http_get(addr, "/nocb");
        assert!(next.starts_with("HTTP/1.1 200"), "{mode} {path}: next: {next:?}");
        assert_eq!(x_cb(&next), "", "{mode} {path}: a finished request's callback leaked: {next:?}");
        assert_eq!(raw_response_body(&next), "plain", "{mode} {path}: next body: {next:?}");
    }
}

/// The callback edits the headers of a response in the default worker mode.
#[test]
fn web_header_register_callback_edits_the_response_headers() {
    let dir = make_test_dir("web_header_callback_worker");
    let binary = compile_web(&dir, HEADER_CALLBACK_ROUTER, "app");
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    assert_header_callback_cases(&addr, "worker");
}

/// The same scenarios hold in the application lifecycle, where the worker outlives requests.
#[test]
fn web_header_register_callback_edits_the_response_headers_in_application_mode() {
    let dir = make_test_dir("web_header_callback_application");
    let source = r#"<?php
class CallbackApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        switch ($request->path) {
            case '/cb': header_register_callback(function () { header('X-Cb: one'); }); echo "body"; break;
            case '/empty': header_register_callback(function () { header('X-Cb: empty'); http_response_code(202); }); break;
            case '/replace': header_register_callback(function () { header('X-Cb: first'); }); header_register_callback(function () { header('X-Cb: second'); }); echo "r"; break;
            case '/late': echo "a"; header_register_callback(function () { header('X-Cb: late'); }); echo "b"; break;
            case '/ob': ob_start(); header_register_callback(function () { header('X-Cb: ob'); }); echo "buffered"; ob_end_flush(); break;
            case '/upper': \HEADER_REGISTER_CALLBACK(function () { header('X-Cb: upper'); }); echo "u"; break;
            default: echo "plain";
        }
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new CallbackApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "app", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    assert_header_callback_cases(&addr, "application");
}
