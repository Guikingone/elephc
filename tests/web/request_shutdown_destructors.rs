//! Purpose:
//! Pins the end of a request in the request lifecycle to php's shutdown order: globals released
//! first, then every still-live object's destructor in handle order, with no cycle collection.
//!
//! Called from:
//! - `tests/web_tests.rs` through Rust's integration test harness.
//!
//! Key details:
//! - The destructors append to a log file because they run after the response body is built.
//! - The expected order is what `php -n` prints for the same script at its end (php-fpm's request
//!   end is the same shutdown sequence).
//! - A file handle left open by a cycle must be closed by request end, so descriptors stay flat.

use super::*;

/// The fixture: two globals, two cycles that are garbage once the function returns, a self cycle
/// kept alive by a global, and an object only a cycle reaches.
fn fixture_source(log: &Path) -> String {
    format!(
        r#"<?php
class Node {{
    public $peer; public $extra;
    function __construct(public string $name) {{}}
    function __destruct() {{ file_put_contents('{log}', $this->name . "\n", FILE_APPEND); }}
}}
function mk($n) {{ $a = new Node($n . 'a'); $b = new Node($n . 'b'); $a->peer = $b; $b->peer = $a; }}
$g1 = new Node('g1'); $g2 = new Node('g2');
mk('c1'); mk('c2');
$keep = new Node('keep'); $keep->peer = $keep;
$o = new Node('onlycycle'); $holder = new Node('holder'); $holder->peer = $holder; $holder->extra = $o; unset($o);
$late = new Node('late');
echo 'body';
"#,
        log = log.display()
    )
}

/// Destructors run at request end in php's order, once per object, and a later request starts clean.
#[test]
fn request_end_runs_destructors_in_php_shutdown_order() {
    let fixture = make_test_dir("web_request_shutdown_order");
    let log = fixture.join("destructors.log");
    let binary = compile_web(&fixture, &fixture_source(&log), "shutdown_order");
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    for _ in 0..3 {
        assert!(http_get(&addr, "/").contains("body"));
    }
    // Every request ends like a php request: its destructors have run before the response.
    let expected = "late\ng2\ng1\nc1a\nc1b\nc2a\nc2b\nkeep\nonlycycle\nholder\n";
    assert_eq!(fs::read_to_string(&log).unwrap(), expected.repeat(3));
    let _ = fs::remove_dir_all(&fixture);
}

/// A file handle owned only by a garbage cycle is closed by request end: the descriptor table
/// stays bounded across more requests than the default soft limit (256) allows leaking.
#[test]
fn request_end_closes_native_handles_held_by_cycles() {
    let fixture = make_test_dir("web_request_shutdown_native");
    let source = r#"<?php
class H { public $peer; public $fh; function __construct() { $this->fh = fopen(__FILE__, 'r'); } }
$a = new H; $b = new H; $a->peer = $b; $b->peer = $a;
echo $a->fh ? 'ok' : 'fail';
"#;
    let binary = compile_web(&fixture, source, "shutdown_native");
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    for i in 0..400 {
        assert!(http_get(&addr, "/").ends_with("ok"), "request {i} could not open a handle");
    }
    let _ = fs::remove_dir_all(&fixture);
}
