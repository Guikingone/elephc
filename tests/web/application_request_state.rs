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

/// A zone the bootstrap set with `date_default_timezone_set()` is the boot value of every worker:
/// with several of them, each request starts from it whichever process serves it.
#[test]
fn web_application_workers_start_each_request_from_the_bootstrap_timezone() {
    let dir = make_test_dir("web_app_state_tz_workers");
    let source = r#"<?php
class ZoneApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        echo getmypid(), '|', date_default_timezone_get();
        date_default_timezone_set('Asia/Tokyo');
    }
    public function shutdown(): void {}
}
date_default_timezone_set('Europe/Paris');
Elephc\Web\Worker::register(new ZoneApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "tz_workers", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "4", &[]);
    for _ in 0..40 {
        let body = raw_response_body(&http_get(&addr, "/z")).trim().to_owned();
        assert!(body.ends_with("|Europe/Paris"), "{body}");
    }
}

/// The "default zone is UTC" fact `strtotime("now")` reads follows the restored zone.
#[test]
fn web_application_request_restores_the_utc_fact_for_strtotime() {
    assert_state_restored(
        "tznow",
        "date_default_timezone_set('Europe/Paris'); strtotime('now');",
        "strtotime('now', 1729989000) . date('H', 0)",
    );
}

/// `DateTime::getLastErrors()` is forgotten at the request boundary, as php forgets it.
#[test]
fn web_application_request_forgets_date_errors() {
    assert_state_restored("dateerr", "date_create('nope');", "var_export(DateTime::getLastErrors(), true)");
}

/// A `getLastErrors()` array the application keeps outlives the request that built it: the
/// boundary releases only the engine's own record.
#[test]
fn web_application_kept_date_errors_survive_the_request_boundary() {
    let dir = make_test_dir("web_app_state_dateerr_kept");
    let source = r#"<?php
class KeepApplication implements Elephc\Web\WorkerApplication {
    private mixed $kept = null;
    public function handle(Elephc\Web\Request $request): void {
        if ($request->path === '/keep') { date_create('2024-02-30 25:00 nope'); $this->kept = DateTime::getLastErrors(); echo 'kept'; return; }
        $noise = [];
        for ($i = 0; $i < 200; $i++) { $noise[] = str_repeat('y', 20 + $i % 60) . $request->path; $noise[] = [$i, 'n' . $i]; }
        echo json_encode($this->kept);
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new KeepApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "dateerr_kept", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let body = |path: &str| raw_response_body(&http_get(&addr, path)).trim().to_owned();
    assert_eq!(body("/keep"), "kept");
    let expected = r#"{"warning_count":1,"warnings":{"22":"The parsed date was invalid"},"error_count":2,"errors":{"11":"Unexpected character","17":"The timezone could not be found in the database"}}"#;
    assert_eq!(body("/dump"), expected);
    assert_eq!(body("/again"), expected);
}

/// Requests that fail to parse a date string leave no block behind in the worker's heap.
#[test]
fn web_application_date_errors_do_not_leak_between_requests() {
    let dir = make_test_dir("web_app_state_dateerr_leak");
    let source = r#"<?php
class DateLeakApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        date_create('2024-02-30 25:00 nope');
        $errors = DateTime::getLastErrors();
        echo $errors['error_count'] > 0 ? 'bad' : 'fine', '|', memory_get_usage();
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new DateLeakApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "dateerr_leak", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let usage = || -> i64 {
        let body = raw_response_body(&http_get(&addr, "/x")).trim().to_owned();
        assert!(body.starts_with("bad|"), "{body}");
        body.split('|').nth(1).unwrap().parse().unwrap()
    };
    for _ in 0..20 { usage(); }
    let before = usage();
    for _ in 0..300 { usage(); }
    let after = usage();
    assert!(after - before < 4_000, "300 failed parses grew the heap by {} bytes", after - before);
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

/// An `ini_set()` of a request does not reach the next request (core, `include_path`,
/// `memory_limit` and an `opcache.*` directive each live in a different store).
#[test]
fn web_application_request_restores_ini_values() {
    assert_state_restored(
        "ini",
        "ini_set('pcre.backtrack_limit', '5'); ini_set('include_path', '/nowhere'); ini_set('memory_limit', '64M'); ini_set('display_errors', '0'); ini_set('opcache.revalidate_freq', '99'); ini_restore('pcre.jit');",
        "ini_get('pcre.backtrack_limit') . '|' . ini_get('include_path') . '|' . ini_get('memory_limit') . '|' . ini_get('display_errors') . '|' . ini_get('opcache.revalidate_freq') . '|' . ini_get('pcre.jit')",
    );
}

/// The value the bootstrap set is the boot value: a request change unwinds to it, not to the
/// compile-time default, and a second change of the same option in one request keeps the first
/// previous value.
#[test]
fn web_application_request_restores_ini_to_the_bootstrap_value() {
    let dir = make_test_dir("web_app_state_ini_boot");
    let source = r#"<?php
class IniBootApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        if ($request->path === '/mutate') {
            ini_set('opcache.revalidate_freq', '5'); ini_set('pcre.jit', '0');
            ini_set('opcache.revalidate_freq', '6');
            ini_restore('opcache.file_update_protection');
            echo 'mutated';
            return;
        }
        echo ini_get('opcache.revalidate_freq'), '|', ini_get('opcache.file_update_protection');
    }
    public function shutdown(): void {}
}
ini_set('opcache.revalidate_freq', '77');
ini_set('opcache.file_update_protection', '4242');
Elephc\Web\Worker::register(new IniBootApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "ini_boot", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let body = |path: &str| raw_response_body(&http_get(&addr, path)).trim().to_owned();
    assert_eq!(body("/state"), "77|4242");
    assert_eq!(body("/mutate"), "mutated");
    assert_eq!(body("/state"), "77|4242");
}

/// A constant a request defines is gone for the next request (which may define it again with
/// another value), while a constant the bootstrap defined stays.
#[test]
fn web_application_request_forgets_request_time_constants() {
    let dir = make_test_dir("web_app_state_define");
    let source = r#"<?php
class DefineApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        $seen = defined('REQUEST_ONLY') ? 'yes' : 'no';
        $boot = defined('BOOT_CONST') ? BOOT_CONST : 'missing';
        if ($request->path === '/first') {
            define('REQUEST_ONLY', 'first');
        } else {
            define('REQUEST_ONLY', 'second');
        }
        echo $seen, '|', REQUEST_ONLY, '|', $boot;
    }
    public function shutdown(): void {}
}
if ($argc > 0) { define('BOOT_CONST', 'boot'); }
Elephc\Web\Worker::register(new DefineApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "define", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let body = |path: &str| raw_response_body(&http_get(&addr, path)).trim().to_owned();
    assert_eq!(body("/first"), "no|first|boot");
    assert_eq!(body("/second"), "no|second|boot");
    assert_eq!(body("/first"), "no|first|boot");
}

/// A request's `ini_set('precision', …)` does not outlive the request, in the application
/// lifecycle and in the classic per-request script.
#[test]
fn web_request_restores_precision() {
    let application = r#"<?php
class PrecisionApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        $before = (string) (1 / 3);
        if ($request->path === '/set') { ini_set('precision', '3'); }
        echo $before, '|', ini_get('precision'), '|', 1 / 3;
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new PrecisionApplication());
"#;
    let script = r#"<?php
$before = (string) (1 / 3);
if ($_SERVER['REQUEST_URI'] === '/set') { ini_set('precision', '3'); }
echo $before, '|', ini_get('precision'), '|', 1 / 3;
"#;
    for (stem, source, flags) in [
        ("precision_app", application, vec!["--web-lifecycle=application"]),
        ("precision_script", script, Vec::new()),
    ] {
        let dir = make_test_dir(&format!("web_state_{stem}"));
        let binary = compile_web_with_flags(&dir, source, stem, &flags);
        let addr = format!("127.0.0.1:{}", free_port());
        let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
        let body = |path: &str| raw_response_body(&http_get(&addr, path)).trim().to_owned();
        assert_eq!(body("/get"), "0.33333333333333|14|0.33333333333333", "{stem}");
        assert_eq!(body("/set"), "0.33333333333333|3|0.333", "{stem}");
        assert_eq!(body("/get"), "0.33333333333333|14|0.33333333333333", "{stem}: the value outlived its request");
    }
}

/// A constant a request defines with a computed name is forgotten with the request, like a
/// literal-name one; the bootstrap's computed-name constants stay.
#[test]
fn web_application_request_forgets_computed_name_constants() {
    let dir = make_test_dir("web_app_state_dynamic_define");
    let source = r#"<?php
class DynamicDefineApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        $name = strtoupper(substr($request->path, 1));
        $seen = defined($name) ? 'yes' : 'no';
        $boot = defined('DYN_BOOT') ? DYN_BOOT : 'missing';
        $defined = define($name, $request->path) ? 'defined' : 'refused';
        echo $seen, '|', $defined, '|', constant($name), '|', $boot;
    }
    public function shutdown(): void {}
}
$boot_name = strtoupper($argc > 0 ? 'dyn_boot' : 'x');
define($boot_name, 'boot');
Elephc\Web\Worker::register(new DynamicDefineApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "dynamic_define", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let body = |path: &str| raw_response_body(&http_get(&addr, path)).trim().to_owned();
    assert_eq!(body("/alpha"), "no|defined|/alpha|boot");
    assert_eq!(body("/alpha"), "no|defined|/alpha|boot", "the constant outlived its request");
    assert_eq!(body("/beta"), "no|defined|/beta|boot");
    let refused = body("/dyn_boot");
    assert!(
        // An application worker starts with `html_errors` on, as php-fpm does.
        refused.starts_with("<br />\n<b>Warning</b>:  Constant DYN_BOOT already defined in ") && refused.ends_with("<br />\nyes|refused|boot|boot"),
        "the bootstrap's constant must stay, and redefining it warns as php does: {refused}"
    );
}

/// A request-time `define()` of a string constant does not leak the previous request's value:
/// the worker's live heap stays flat over many requests.
#[test]
fn web_application_request_time_define_does_not_leak_the_old_value() {
    let dir = make_test_dir("web_app_state_define_leak");
    let source = r#"<?php
class LeakApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        define('LEAKY_CONST', str_repeat('x', 4000 + strlen($request->path)));
        echo strlen(LEAKY_CONST), '|', memory_get_usage();
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new LeakApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "define_leak", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let usage = |path: &str| -> i64 {
        let body = raw_response_body(&http_get(&addr, path)).trim().to_owned();
        body.split('|').nth(1).unwrap().parse().unwrap()
    };
    for _ in 0..20 { usage("/warm"); }
    let before = usage("/warm");
    for _ in 0..300 { usage("/warm"); }
    let after = usage("/warm");
    assert!(after - before < 300_000, "300 requests grew the heap by {} bytes (4000 each leaked would be 1.2 MB)", after - before);
}

/// A constant interpreted code defines during a request, or a compiled `define()` publishes to
/// it, is gone for the next request and freed; the bootstrap's eval constants stay.
#[test]
fn web_application_request_forgets_eval_constants() {
    let dir = make_test_dir("web_app_state_eval_define");
    let source = r#"<?php
class EvalDefineApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        $name = strtoupper(substr($request->path, 1, 1));
        $boot = eval('return defined("EV_BOOT") ? EV_BOOT : "missing";');
        $seen = eval('return defined("EV_' . $name . '") ? "yes" : "no";');
        eval('define("EV_' . $name . '", str_repeat("v", 4000));');
        define('COMPILED_REQUEST', str_repeat('c', 4000));
        echo $boot, '|', $seen, '|', strlen(eval('return EV_' . $name . ';')), '|',
            strlen(eval('return COMPILED_REQUEST;')), '|', memory_get_usage();
    }
    public function shutdown(): void {}
}
eval('define("EV_BOOT", "boot' . ($argc >= 0 ? '' : 'x') . '");');
Elephc\Web\Worker::register(new EvalDefineApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "eval_define", &["--web-lifecycle=application", "--with-eval"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let body = |path: &str| raw_response_body(&http_get(&addr, path)).trim().to_owned();
    let request = |path: &str| -> i64 {
        let body = body(path);
        let (state, usage) = body.rsplit_once('|').expect("state|usage");
        assert_eq!(state, "boot|no|4000|4000", "{body}");
        usage.parse().unwrap()
    };
    for _ in 0..20 { request("/a"); }
    let before = request("/a");
    for _ in 0..300 { request("/a"); }
    request("/b");
    let after = request("/a");
    assert!(after - before < 300_000, "300 requests grew the heap by {} bytes", after - before);
}

/// `ini_set('serialize_precision', …)` does not outlive its request, and an uncaught report
/// reaches the response for every `display_errors` spelling php-fpm displays, `stderr` included.
#[test]
fn web_application_request_restores_serialize_precision_and_stderr_report() {
    let dir = make_test_dir("web_app_state_serprec");
    let source = r#"<?php
class PrecisionApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        if ($request->path === '/set') { ini_set('serialize_precision', '3'); }
        if (str_starts_with($request->path, '/throw/')) {
            ini_set('display_errors', substr($request->path, 7));
            throw new RuntimeException('boom');
        }
        echo json_encode(1/3);
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new PrecisionApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "serprec", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let body = |path: &str| raw_response_body(&http_get(&addr, path)).to_owned();
    assert_eq!(body("/state").trim(), "0.3333333333333333");
    assert_eq!(body("/set").trim(), "0.333");
    assert_eq!(body("/state").trim(), "0.3333333333333333");
    for mode in ["stderr", "2", "on"] {
        let report = body(&format!("/throw/{mode}"));
        assert!(report.contains("Uncaught RuntimeException: boom"), "{mode}: {report}");
    }
    assert_eq!(body("/throw/off"), "");
}

/// A PHP fatal error in a request is answered as php-fpm answers it (200 with the displayed
/// message while `display_errors` is on, a 500 without it when it is off) and the worker keeps serving: the
/// following request is answered, by a fresh worker the master starts after the recycle.
fn assert_fatal_is_contained(stem: &str, display_errors: &str, trigger: &str, message: &str, expect_message: bool) {
    let dir = make_test_dir(&format!("web_app_fatal_{stem}"));
    let source = format!(r#"<?php
class FatalApplication implements Elephc\Web\WorkerApplication {{
    public function handle(Elephc\Web\Request $request): void {{
        ini_set('display_errors', '{display_errors}');
        if ($request->path === '/fatal') {{
            {trigger}
            echo 'unreachable';
            return;
        }}
        echo 'ok';
    }}
    public function shutdown(): void {{}}
}}
Elephc\Web\Worker::register(new FatalApplication());
"#);
    let binary = compile_web_with_flags(&dir, &source, stem, &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    assert_eq!(raw_response_body(&http_get(&addr, "/ok")).trim(), "ok");
    let response = http_get(&addr, "/fatal");
    let status = if expect_message { "HTTP/1.1 200" } else { "HTTP/1.1 500" };
    assert!(response.starts_with(status), "{response}");
    let body = raw_response_body(&response);
    assert_eq!(body.contains(message), expect_message, "{response}");
    assert!(!body.contains("unreachable"), "{response}");
    let mut served = false;
    for _ in 0..40 {
        if http_get_with_timeout(&addr, "/ok", Duration::from_secs(2))
            .is_ok_and(|reply| raw_response_body(&reply).trim() == "ok")
        {
            served = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(served, "the server must keep answering after a fatal error");
}

/// With `display_errors` on the fatal message is the body of a 200 response.
#[test]
fn web_application_fatal_error_is_answered_with_its_message() {
    assert_fatal_is_contained("fatal_on", "1", "trigger_error('custom fatal', E_USER_ERROR);", "<b>Fatal error</b>:  custom fatal", true);
}

/// With `display_errors` off the 500 response carries no message.
#[test]
fn web_application_fatal_error_is_answered_without_message_when_display_errors_is_off() {
    assert_fatal_is_contained("fatal_off", "0", "trigger_error('custom fatal', E_USER_ERROR);", "<b>Fatal error</b>:  custom fatal", false);
}

/// A memory-limit fatal error is answered like any other fatal error.
#[test]
fn web_application_memory_limit_fatal_error_is_answered() {
    assert_fatal_is_contained(
        "fatal_memory", "1",
        "ini_set('memory_limit', '16M'); $big = str_repeat('x', 100000000);",
        "Allowed memory size of", true,
    );
}

/// An uncaught exception is answered and the worker keeps serving; the default `display_errors`
/// keeps the status at 200, as php-fpm does.
#[test]
fn web_application_uncaught_exception_is_answered_and_the_worker_serves_on() {
    let dir = make_test_dir("web_app_uncaught");
    let source = r#"<?php
class ThrowApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        if ($request->path === '/throw') { throw new RuntimeException('boom'); }
        echo 'ok';
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new ThrowApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "uncaught", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    assert!(http_get(&addr, "/throw").starts_with("HTTP/1.1 200"));
    assert_eq!(raw_response_body(&http_get(&addr, "/ok")).trim(), "ok");
}

/// An uncaught exception in an application request prints php's "Fatal error: Uncaught" report in
/// the response body while `display_errors` is on, and nothing when it is off; the status is 200
/// while shown and 500 while hidden, as php-fpm answers, and the worker keeps serving (an exception is not a fatal: no recycle).
#[test]
fn web_application_uncaught_exception_report_follows_display_errors() {
    let dir = make_test_dir("web_app_uncaught_report");
    let source = r#"<?php
class ReportApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        if ($request->path === '/quiet') { ini_set('display_errors', '0'); }
        if ($request->path !== '/ok') { echo 'pre'; throw new RuntimeException('boom <&"'); }
        echo 'ok';
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new ReportApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "uncaught_report", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let loud = http_get(&addr, "/throw");
    assert!(loud.starts_with("HTTP/1.1 200"), "{loud}");
    let body = raw_response_body(&loud);
    // php's html_errors is on by default outside the CLI.
    assert!(body.starts_with("pre<br />\n<b>Fatal error</b>:  Uncaught RuntimeException: boom &lt;&amp;&quot; in "), "{loud}");
    assert!(body.contains(":5\nStack trace:\n#0 "), "{loud}");
    assert!(body.contains("\n  thrown in <b>"), "{loud}");
    assert!(body.ends_with("</b> on line <b>5</b><br />\n"), "{loud}");
    let quiet = http_get(&addr, "/quiet");
    assert!(quiet.starts_with("HTTP/1.1 500"), "{quiet}");
    assert_eq!(raw_response_body(&quiet), "pre", "{quiet}");
    let again = http_get(&addr, "/throw");
    assert!(raw_response_body(&again).starts_with("pre<br />\n<b>Fatal error</b>"), "ini_set must not leak: {again}");
    assert_eq!(raw_response_body(&http_get(&addr, "/ok")).trim(), "ok");

    let plain_dir = make_test_dir("web_app_uncaught_report_plain");
    let binary = compile_web_with_flags(&plain_dir, source, "uncaught_plain", &["--web-lifecycle=application", "--ini", "html_errors=0"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let response = http_get(&addr, "/throw");
    let body = raw_response_body(&response);
    assert!(body.starts_with("pre\nFatal error: Uncaught RuntimeException: boom <&\" in "), "{response}");
    assert!(body.ends_with(" on line 5\n"), "{response}");
}

/// The status and headers of a failed request follow php-fpm 8.5: a failure is a 500 only while
/// `display_errors` is off and the script set no other status; its headers are sent either way.
#[test]
fn web_application_failure_status_and_headers_match_php_fpm() {
    let dir = make_test_dir("web_app_failure_status");
    let source = r#"<?php
class StatusApplication implements Elephc\Web\WorkerApplication {
    public function handle(Elephc\Web\Request $request): void {
        [, $display, $code, $kind] = explode('/', $request->path);
        ini_set('display_errors', $display);
        header('X-App: kept');
        if ($code !== '0') { http_response_code((int) $code); }
        if ($kind === 'throw') { throw new RuntimeException('boom'); }
        if ($kind === 'fatal') { trigger_error('custom', E_USER_ERROR); }
        missing_function_for_this_test();
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new StatusApplication());
"#;
    let binary = compile_web_with_flags(&dir, source, "failure_status", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server_with_args(&binary, &addr, "1", &[]);
    for kind in ["throw", "fatal", "undefined"] {
        for (path, status) in [("0/0", 500), ("0/404", 404), ("0/200", 500), ("1/0", 200), ("1/201", 201), ("stderr/0", 200)] {
            let mut response = http_get(&addr, &format!("/{path}/{kind}"));
            // A fatal recycles the worker; wait for its replacement.
            for _ in 0..40 {
                if response.starts_with("HTTP/1.1") { break; }
                std::thread::sleep(Duration::from_millis(250));
                response = http_get(&addr, &format!("/{path}/{kind}"));
            }
            assert!(response.starts_with(&format!("HTTP/1.1 {status}")), "{path}/{kind}: {response}");
            assert!(response.to_ascii_lowercase().contains("\r\nx-app: kept\r\n"), "{path}/{kind}: {response}");
        }
    }
}

/// A request's `ini_set('date.timezone', …)` does not reach the next request, whether the boot
/// zone came from the directive or from `date_default_timezone_set()`.
#[test]
fn web_application_request_restores_date_timezone() {
    assert_state_restored(
        "ini_tz",
        "ini_set('date.timezone', 'Asia/Tokyo');",
        "date_default_timezone_get() . '|' . ini_get('date.timezone') . '|' . date('H:i', 0)",
    );
}
