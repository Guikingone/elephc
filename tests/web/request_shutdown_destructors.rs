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

/// Source shared by the heap-debug and counter tests: every request builds cycles with and
/// without destructors, a global holder and a native handle, then answers with the collector's
/// productive-run counter.
const CYCLE_APP: &str = r#"<?php
class N { public $peer; public $fh; function __destruct() { $this->peer = null; } }
class Q { public $peer; }
function mk() { $a = new N; $b = new N; $a->peer = $b; $b->peer = $a; $c = new Q; $c->peer = $c; $c->arr = [1, 2, 3]; }
for ($i = 0; $i < 20; $i++) { mk(); }
$keep = new N; $keep->peer = $keep; $keep->fh = fopen(__FILE__, 'r');
echo 'runs=', gc_status()['runs'];
"#;

/// 100 requests under `--heap-debug` end cleanly: every request is answered, each one prints its
/// allocator report, and the allocator never reports a double free or a corrupt block.
#[test]
fn request_end_is_heap_debug_clean_over_100_requests() {
    let fixture = make_test_dir("web_request_shutdown_heap_debug");
    let binary = compile_web_with_flags(&fixture, CYCLE_APP, "shutdown_heap_debug", &["--heap-debug"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let stderr_path = fixture.join("server.stderr");
    let stderr = fs::File::create(&stderr_path).expect("create heap-debug stderr capture");
    let mut child = Command::new(&binary)
        .args(["--listen", &addr, "--workers", "1"])
        .stderr(Stdio::from(stderr))
        .spawn_group()
        .expect("spawn heap-debug server");
    wait_until_ready(&addr);
    for i in 0..100 {
        let body = http_get(&addr, "/");
        assert!(body.contains("runs="), "request {i} failed: {body:?}");
    }
    let _ = Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
    let _ = child.wait();
    let diagnostics = fs::read_to_string(&stderr_path).expect("read heap-debug diagnostics");
    assert_eq!(diagnostics.matches("HEAP DEBUG: allocs=").count(), 100, "{diagnostics:.2000}");
    for bad in ["double free", "corrupt", "invalid free", "use after free"] {
        assert!(!diagnostics.contains(bad), "heap debug reported {bad:?}: {diagnostics:.2000}");
    }
    let _ = fs::remove_dir_all(&fixture);
}

/// No cycle collection runs at request end: the collector's run counter, read at the start of
/// each request, never moves across 30 requests that each strand cycles (the old reset ran a
/// collection per request and counted every productive one).
#[test]
fn request_end_runs_no_cycle_collection() {
    let fixture = make_test_dir("web_request_shutdown_no_collection");
    let binary = compile_web(&fixture, CYCLE_APP, "shutdown_no_collection");
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    for i in 0..30 {
        let body = http_get(&addr, "/");
        assert!(body.ends_with("runs=0"), "request {i} saw a collection: {body:?}");
    }
    let _ = fs::remove_dir_all(&fixture);
}
