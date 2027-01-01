//! Purpose:
//! End-to-end tests for PHP fatal errors in a classic `--web` handler: the request is answered,
//! the message reaches the server's log and the worker is replaced.
//!
//! Called from:
//! - `tests/web_tests.rs` through Rust's test harness.
//!
//! Key details:
//! - A fatal used to end the worker at once: the client saw a closed connection and the message
//!   was lost with the response buffer, so a server that failed on every request said nothing.
//! - The front controller fixture is the shape of Symfony Runtime's `autoload_runtime.php`,
//!   which includes the entry script again for its returned closure.

use super::*;

/// One server process with its standard error kept in a file.
struct Logged {
    guard: ServerGuard,
    log: PathBuf,
    addr: String,
}

/// Starts `binary` with one worker, its log in `dir/<name>.err`.
fn serve_logged(dir: &Path, binary: &Path, name: &str) -> Logged {
    let addr = format!("127.0.0.1:{}", free_port());
    let log = dir.join(format!("{name}.err"));
    let guard = Command::new(binary)
        .args(["--listen", &addr, "--workers", "1"])
        .stderr(fs::File::create(&log).unwrap())
        .spawn_group()
        .expect("spawn");
    wait_until_ready(&addr);
    Logged { guard, log, addr }
}

/// Requests `/ok` until the worker that replaces a recycled one answers.
fn wait_for_ok(addr: &str) {
    for _ in 0..80 {
        if http_get_with_timeout(addr, "/ok", Duration::from_secs(2))
            .is_ok_and(|reply| raw_response_body(&reply).trim() == "ok")
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the server must keep answering after a fatal error");
}

const FATALS: &str = r#"<?php
function rec(int $n): int { return rec($n + 1) + 1; }
$path = $_SERVER['REQUEST_URI'] ?? '/';
register_shutdown_function(function () use ($path) { if ($path !== '/ok') { echo '[shutdown]'; } });
if ($path === '/stack') { echo 'before '; echo rec(0); }
if ($path === '/memory') { echo 'before '; ini_set('memory_limit', '16M'); echo strlen(str_repeat('x', 100000000)); }
echo 'ok';
"#;

/// A call-stack overflow and a memory exhaustion are answered as php answers a fatal: the message
/// follows the output while `display_errors` is on, a `500` without it when off. Both reach the
/// server's log either way, shutdown functions run, and a fresh worker serves the next request.
#[test]
fn web_fatal_errors_are_answered_and_logged() {
    let dir = make_test_dir("web_fatal_answered");
    for (name, shown, flags) in [("on", true, &[][..]), ("off", false, &["--ini", "display_errors=0"][..])] {
        let binary = compile_web_with_flags(&dir, FATALS, name, flags);
        let mut server = serve_logged(&dir, &binary, name);
        for (path, message) in [("/stack", "Maximum call stack size of"), ("/memory", "Allowed memory size of")] {
            let response = http_get(&server.addr, path);
            let status = if shown { "HTTP/1.1 200" } else { "HTTP/1.1 500" };
            assert!(response.starts_with(status), "{name} {path}: {response:?}");
            let body = raw_response_body(&response);
            assert!(body.starts_with("before "), "{name} {path}: {response:?}");
            assert_eq!(body.contains(message), shown, "{name} {path}: {response:?}");
            assert!(body.trim_end().ends_with("[shutdown]"), "{name} {path}: {response:?}");
            let log = fs::read_to_string(&server.log).unwrap();
            assert_eq!(log.matches(message).count(), 1, "{name} {path}: {log}");
            let line = log.lines().find(|line| line.contains(message)).unwrap();
            assert!(line.starts_with("PHP Fatal error: "), "{name} {path}: {log}");
            wait_for_ok(&server.addr);
        }
        let _ = server.guard.kill();
        let _ = server.guard.wait();
    }
    let _ = fs::remove_dir_all(&dir);
}

/// `log_errors=0` keeps a fatal out of the server's log; the response still shows it.
#[test]
fn web_fatal_error_log_follows_log_errors() {
    let dir = make_test_dir("web_fatal_unlogged");
    let binary = compile_web_with_flags(&dir, FATALS, "quiet", &["--ini", "log_errors=0"]);
    let mut server = serve_logged(&dir, &binary, "quiet");
    let response = http_get(&server.addr, "/stack");
    let _ = server.guard.kill();
    let _ = server.guard.wait();
    assert!(response.contains("Maximum call stack size of"), "{response:?}");
    let log = fs::read_to_string(&server.log).unwrap();
    assert!(!log.contains("Fatal error"), "{log}");
    let _ = fs::remove_dir_all(&dir);
}

/// Writes a front controller, its runtime and an autoloader whose included file declares a
/// function without a guard, and builds it. `prologue` is code the entry runs before its return.
fn compile_front_controller(dir: &Path, prologue: &str) -> PathBuf {
    fs::create_dir_all(dir.join("vendor")).unwrap();
    fs::write(dir.join("vendor/functions.php"), "<?php\nfunction helper(): string { return 'helped'; }\n").unwrap();
    fs::write(
        dir.join("vendor/autoload.php"),
        "<?php\nrequire_once __DIR__.'/functions.php';\nreturn new stdClass;\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/runtime.php"),
        r#"<?php
if (true === (require_once __DIR__.'/autoload.php') || empty($_SERVER['SCRIPT_FILENAME'])) { return; }
class Resolver {
    public function __construct(private mixed $app) {}
    public function run(): string { return ($this->app)(['env' => 'dev']); }
}
$app = require $_SERVER['SCRIPT_FILENAME'];
if (!is_object($app)) { throw new TypeError('Invalid return value: '.get_debug_type($app)); }
echo (new Resolver($app))->run();
exit(0);
"#,
    )
    .unwrap();
    let entry = format!(
        "<?php\n{prologue}require_once __DIR__.'/vendor/runtime.php';\nreturn function (array $context) {{ return 'app '.$context['env'].' '.helper(); }};\n"
    );
    compile_web_with_flags(dir, &entry, "index", &[])
}

/// A front controller the runtime includes again is served although an autoloaded file declares an
/// unguarded function. The resolver publishes such a function through a variant group, which made
/// the entry lose its include unit: Symfony Demo's dev build ended the worker on every request.
#[test]
fn web_front_controller_is_served_with_an_autoloaded_function() {
    let dir = make_test_dir("web_front_controller_function");
    let binary = compile_front_controller(&dir, "");
    let mut server = serve_logged(&dir, &binary, "index");
    for _ in 0..2 {
        let response = http_get(&server.addr, "/");
        assert!(response.starts_with("HTTP/1.1 200"), "{response:?}");
        assert_eq!(raw_response_body(&response).trim(), "app dev helped", "{response:?}");
    }
    let _ = server.guard.kill();
    let _ = server.guard.wait();
    let _ = fs::remove_dir_all(&dir);
}

/// A front controller with code before its runtime include is included again by that runtime, and
/// its top level runs a second time, as php does (`php -S` answers `top top app dev helped`).
#[test]
fn web_front_controller_top_level_runs_again_when_the_runtime_includes_it() {
    let dir = make_test_dir("web_front_controller_top_level");
    let binary = compile_front_controller(&dir, "echo 'top ';\n");
    let mut server = serve_logged(&dir, &binary, "index");
    let response = http_get(&server.addr, "/");
    let _ = server.guard.kill();
    let _ = server.guard.wait();
    let log = fs::read_to_string(&server.log).unwrap();
    assert!(response.starts_with("HTTP/1.1 200"), "{response:?}");
    assert_eq!(raw_response_body(&response), "top top app dev helped", "{response:?}");
    assert!(!log.contains("PHP Fatal error: "), "{log}");
    let _ = fs::remove_dir_all(&dir);
}
