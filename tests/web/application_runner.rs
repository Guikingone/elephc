//! Purpose:
//! End-to-end tests for serving a DECLARED handler method (`--web-handler`, or `[web] handler` in
//! `elephc.toml`) as the application worker's request handler under `--web-lifecycle=application`.
//!
//! Called from:
//! - `tests/web/application.rs` through the web integration harness.
//!
//! Key details:
//! - The fixture is a front controller ending in `exit($runner->run())`, over a stand-in
//!   `RunnerInterface` and runner; the build config names `RunnerInterface::run`, so the
//!   compiler itself knows no such interface.
//! - One compile serves every scenario by path.

use super::*;

/// Stand-ins for the runner interface, a kernel and an `HttpKernelRunner`-shaped runner.
const FAKES: &str = r#"<?php
namespace Symfony\Component\Runtime {
    interface RunnerInterface { public function run(): int; }
}
namespace App {
    final class Kernel {
        public int $served = 0;
        public function __construct() { file_put_contents('__LOG__', 'boot:' . getmypid() . "\n", FILE_APPEND); }
        public function handle(): string {
            $this->served++;
            if (isset($_GET['fail'])) { throw new \RuntimeException('kernel failure'); }
            if (isset($_GET['env'])) {
                return 'x=' . ($_SERVER['APP_X'] ?? '-') . ' y=' . ($_ENV['APP_Y'] ?? '-')
                    . ' foo=' . ($_SERVER['HTTP_X_FOO'] ?? '-');
            }
            $body = file_get_contents('php://input');
            $answer = 'pid=' . getmypid() . ' served=' . $this->served . ' q=' . ($_GET['q'] ?? '-')
                . ' body=' . strlen($body) . ' leak=' . ($_GET['leak'] ?? '-');
            $_GET['leak'] = 'stale';
            return $answer;
        }
        public function shutdown(): void { file_put_contents('__LOG__', "shutdown\n", FILE_APPEND); }
    }
    final class KernelRunner implements \Symfony\Component\Runtime\RunnerInterface {
        public function __construct(private Kernel $kernel) {}
        public function run(): int {
            file_put_contents('__LOG__', "run\n", FILE_APPEND);
            echo $this->kernel->handle();
            return 0;
        }
    }
}
"#;

/// The front controller tail, with `__TAIL__` standing for what follows the `run()` call.
const FRONT: &str = r#"<?php
require __DIR__ . '/fakes.php';
$kernel = new \App\Kernel();
$runner = new \App\KernelRunner($kernel);
__TAIL__
"#;

/// The declared handler: the interface method, resolved to every implementor.
const HANDLER: &str = "Symfony\\Component\\Runtime\\RunnerInterface::run";

/// Compiles the fixture with the given tail statement and extra build flags.
fn compile_front_with(fixture: &Fixture, tail: &str, flags: &[&str]) -> PathBuf {
    let log = fixture.0.join("lifecycle.log").to_string_lossy().replace('\\', "\\\\").replace('\'', "\\'");
    fs::write(fixture.0.join("fakes.php"), FAKES.replace("__LOG__", &log)).unwrap();
    let source = FRONT.replace("__TAIL__", tail).replace("__LOG__", &log);
    let mut all = vec!["--web-lifecycle=application", "--strict-php"];
    all.extend_from_slice(flags);
    compile_web_with_flags(&fixture.0, &source, "app", &all)
}

/// Compiles the fixture declaring the handler on the command line.
fn compile_front(fixture: &Fixture, tail: &str) -> PathBuf {
    compile_front_with(fixture, tail, &[&format!("--web-handler={HANDLER}")])
}

/// Reads the fixture's lifecycle log lines.
fn log_lines(fixture: &Fixture) -> Vec<String> {
    fs::read_to_string(fixture.0.join("lifecycle.log")).unwrap().lines().map(str::to_string).collect()
}

/// The runner is retained at bootstrap, serves every request with persistent state and fresh
/// superglobals, an escaping exception answers 500 without ending the worker, and the entry's
/// trailing `exit` commits the bootstrap instead of killing the worker.
#[test]
fn runner_serves_requests_after_exit_in_bootstrap() {
    let fixture = Fixture(make_test_dir("web_application_runner"));
    let binary = compile_front(&fixture, "exit($runner->run());");
    let addr = format!("127.0.0.1:{}", free_port());
    let mut server = spawn_server(&binary, &addr, "1");
    let first = body(&addr, "/?q=one");
    let (pid, rest) = first.split_once(" served=").expect("first response");
    assert_eq!(rest, "1 q=one body=0 leak=-", "the bootstrap must not have served a request");
    assert_eq!(body(&addr, "/?q=two"), format!("{pid} served=2 q=two body=0 leak=-"));
    let posted = http_request(&addr, "POST", "/?q=post", &[("Content-Type", "text/plain")], "twelve-bytes");
    assert!(posted.starts_with("HTTP/1.1 200"), "{posted}");
    assert_eq!(raw_response_body(&posted).trim(), format!("{pid} served=3 q=post body=12 leak=-"));
    let failed = http_get(&addr, "/?fail=1");
    assert!(failed.starts_with("HTTP/1.1 200"), "{failed}");
    assert_eq!(body(&addr, "/?q=after"), format!("{pid} served=5 q=after body=0 leak=-"));
    server.kill().unwrap();
    server.wait().unwrap();
    let log = log_lines(&fixture);
    assert_eq!(log.iter().filter(|line| line.starts_with("boot:")).count(), 1, "{log:?}");
    assert_eq!(log.iter().filter(|line| *line == "run").count(), 5, "{log:?}");
}

/// Code after `run()` still executes in the bootstrap, and the commit happens exactly once.
#[test]
fn runner_registration_without_exit_still_commits_once() {
    let fixture = Fixture(make_test_dir("web_application_runner_no_exit"));
    let tail = "$code = $runner->run(); file_put_contents(__DIR__ . '/lifecycle.log', 'after:' . $code . \"\\n\", FILE_APPEND);";
    let binary = compile_front(&fixture, tail);
    let addr = format!("127.0.0.1:{}", free_port());
    let mut server = spawn_server(&binary, &addr, "1");
    assert!(body(&addr, "/?q=x").contains(" served=1 q=x "));
    server.kill().unwrap();
    server.wait().unwrap();
    let log = log_lines(&fixture);
    assert!(log.contains(&"after:0".to_string()), "{log:?}");
    assert_eq!(log.iter().filter(|line| *line == "run").count(), 1, "{log:?}");
}

/// `[web] handler` in the project's `elephc.toml` declares the same handler as the flag.
#[test]
fn manifest_declares_the_handler() {
    let fixture = Fixture(make_test_dir("web_application_runner_manifest"));
    fs::write(fixture.0.join("elephc.toml"), format!("[web]\nhandler = \"{}\"\n", HANDLER.replace('\\', "\\\\"))).unwrap();
    let binary = compile_front_with(&fixture, "exit($runner->run());", &[]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    assert!(body(&addr, "/?q=m").contains(" served=1 q=m "));
    assert!(body(&addr, "/?q=n").contains(" served=2 q=n "));
}

/// The declared handler path closes an active session at the end of each request too, also when
/// the handler throws and when `register_shutdown` is false (the Symfony session storage). The
/// session stayed open and locked in the idle worker, and nothing was written.
#[test]
fn declared_handler_writes_the_session_at_each_request_end() {
    let fixture = Fixture(make_test_dir("web_application_runner_session"));
    fs::write(fixture.0.join("elephc.toml"), format!("[web]\nhandler = \"{}\"\n", HANDLER.replace('\\', "\\\\"))).unwrap();
    let source = r#"<?php
namespace Symfony\Component\Runtime {
    interface RunnerInterface { public function run(): int; }
}
namespace App {
    final class KernelRunner implements \Symfony\Component\Runtime\RunnerInterface {
        public function run(): int {
            session_set_save_handler(new \SessionHandler(), false);
            session_start();
            $_SESSION['n'] = ($_SESSION['n'] ?? 0) + 1;
            echo 'n=' . $_SESSION['n'];
            if (isset($_GET['fail'])) { throw new \RuntimeException('handler failure'); }
            return 0;
        }
    }
    exit((new KernelRunner())->run());
}
"#;
    let binary = compile_web_with_flags(&fixture.0, source, "app", &["--web-lifecycle=application"]);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "2");
    let first = http_get(&addr, "/");
    let sid = first.split("PHPSESSID=").nth(1).and_then(|rest| rest.split(';').next())
        .expect("first request sets the session cookie");
    let cookie = format!("PHPSESSID={sid}");
    for (path, expected) in [("/", "n=2"), ("/?fail=1", "n=3"), ("/", "n=4"), ("/", "n=5")] {
        let response = http_request(&addr, "GET", path, &[("Cookie", &cookie)], "");
        assert!(response.contains(expected), "{path}: {response}");
    }
}

/// Without a declared handler nothing is intercepted, whatever interface the classes implement.
#[test]
fn program_without_a_declared_handler_gets_no_interception() {
    let fixture = Fixture(make_test_dir("web_application_no_runner"));
    let source = r#"<?php
class App implements Elephc\Web\WorkerApplication {
    public function run(): int { return 7; }
    public function handle(Elephc\Web\Request $request): void {
        echo class_exists('Elephc\\Web\\HandlerApplication', false) ? 'present' : 'absent', ':', $this->run();
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new App());
"#;
    let binary = application(&fixture, source);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    assert_eq!(body(&addr, "/"), "absent:7");
}

/// Values the entry wrote into `$_SERVER` and `$_ENV` before `exit($runner->run())` (what Dotenv
/// loading does) stay visible in every request, while request headers stay per request.
#[test]
fn runner_requests_keep_boot_server_and_env_values() {
    let fixture = Fixture(make_test_dir("web_application_runner_boot_env"));
    let tail = "$_SERVER['APP_X'] = 'v'; $_ENV['APP_Y'] = 'w'; exit($runner->run());";
    let binary = compile_front(&fixture, tail);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    let first = http_request(&addr, "GET", "/?env=1", &[("X-Foo", "bar")], "");
    assert_eq!(raw_response_body(&first).trim(), "x=v y=w foo=bar", "{first}");
    assert_eq!(body(&addr, "/?env=1"), "x=v y=w foo=-");
}

/// A runner built the way `HttpKernelRunner` is: the request is captured from the superglobals
/// in the CONSTRUCTOR (`Request::createFromGlobals()` at bootstrap), and `run()` only answers
/// that captured request. Two requests with different URLs and queries must each get their own
/// answer, as php gives when it runs the front controller once per request.
#[test]
fn handler_built_from_the_request_serves_each_request_its_own() {
    let fixture = Fixture(make_test_dir("web_application_runner_ctor_request"));
    let source = r#"<?php
interface Runner { public function run(): int; }
final class Req {
    public function __construct(public string $uri, public array $query, public string $method) {}
    public static function fromGlobals(): self {
        return new self($_SERVER['REQUEST_URI'] ?? '-', $_GET, $_SERVER['REQUEST_METHOD'] ?? '-');
    }
}
final class CtorRunner implements Runner {
    public function __construct(private Req $request) {}
    public function run(): int {
        echo $this->request->method, ' ', $this->request->uri, ' q=', $this->request->query['q'] ?? '-';
        return 0;
    }
}
$runner = new CtorRunner(Req::fromGlobals());
exit($runner->run());
"#;
    let binary = compile_web_with_flags(
        &fixture.0,
        source,
        "app",
        &["--web-lifecycle=application", "--strict-php", "--web-handler=Runner::run"],
    );
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    assert_eq!(body(&addr, "/one?q=a"), "GET /one?q=a q=a");
    assert_eq!(body(&addr, "/two?q=b"), "GET /two?q=b q=b");
}

/// A request-independent constructor argument (an expensive object) is built once at the
/// bootstrap and shared by every request, while the request-dependent one is rebuilt: the
/// heavy object's construction counter stays at one, its hit counter climbs, and each answer
/// carries its own query.
#[test]
fn independent_arguments_are_not_rebuilt_per_request() {
    let fixture = Fixture(make_test_dir("web_application_runner_independent_args"));
    let log = fixture.0.join("built.log").to_string_lossy().replace('\\', "\\\\").replace('\'', "\\'");
    let source = r#"<?php
interface Runner { public function run(): int; }
final class Heavy {
    public int $hits = 0;
    public function __construct() { file_put_contents('__LOG__', "heavy\n", FILE_APPEND); }
}
final class Req {
    public function __construct(public array $query) {}
    public static function fromGlobals(): self { return new self($_GET); }
}
final class CtorRunner implements Runner {
    public function __construct(private Heavy $heavy, private Req $request) {}
    public function run(): int {
        echo 'q=', $this->request->query['q'] ?? '-', ' hits=', ++$this->heavy->hits;
        return 0;
    }
}
$heavy = new Heavy();
$runner = new CtorRunner($heavy, Req::fromGlobals());
exit($runner->run());
"#
    .replace("__LOG__", &log);
    let binary = compile_web_with_flags(
        &fixture.0,
        &source,
        "app",
        &["--web-lifecycle=application", "--strict-php", "--web-handler=Runner::run"],
    );
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    assert_eq!(body(&addr, "/?q=a"), "q=a hits=1");
    assert_eq!(body(&addr, "/?q=b"), "q=b hits=2");
    assert_eq!(body(&addr, "/"), "q=- hits=3");
    let built = fs::read_to_string(fixture.0.join("built.log")).unwrap();
    assert_eq!(built.lines().count(), 1, "the heavy object is built once: {built:?}");
}

/// A constructor argument that reaches the request only through another function's body (a
/// factory reading `$_GET`) is request-dependent too.
#[test]
fn indirect_request_reads_are_rebuilt_per_request() {
    let fixture = Fixture(make_test_dir("web_application_runner_indirect_args"));
    let source = r#"<?php
interface Runner { public function run(): int; }
final class Factory {
    public static function make(): array { return ['who' => $_GET['who'] ?? 'nobody']; }
}
final class CtorRunner implements Runner {
    public function __construct(private array $context) {}
    public function run(): int { echo 'hello ', $this->context['who']; return 0; }
}
exit((new CtorRunner(Factory::make()))->run());
"#;
    let binary = compile_web_with_flags(
        &fixture.0,
        source,
        "app",
        &["--web-lifecycle=application", "--strict-php", "--web-handler=Runner::run"],
    );
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    assert_eq!(body(&addr, "/?who=ann"), "hello ann");
    assert_eq!(body(&addr, "/?who=bob"), "hello bob");
    assert_eq!(body(&addr, "/"), "hello nobody");
}

/// Prelude of the fixtures below: a request value object and a runner built from it.
const REQUEST_RUNNER: &str = r#"<?php
interface Runner { public function run(): int; }
final class Heavy { public int $hits = 0; }
final class Req {
    public function __construct(public array $query) {}
    public static function fromGlobals(): self { return new self($_GET); }
}
final class CtorRunner implements Runner {
    public function __construct(private Req $request, private ?Heavy $heavy = null) {}
    public function run(): int {
        echo 'q=', $this->request->query['q'] ?? '-', ' hits=', $this->heavy === null ? 0 : ++$this->heavy->hits;
        return 0;
    }
}
"#;

/// Builds `REQUEST_RUNNER` plus `tail` as an application worker declaring `Runner::run`, and
/// returns the compiler's raw output (stdout, stderr, status) without asserting success.
fn build_request_runner(name: &str, tail: &str) -> (Fixture, std::process::Output) {
    let fixture = Fixture(make_test_dir(name));
    let php = fixture.0.join("app.php");
    fs::write(&php, format!("{REQUEST_RUNNER}{tail}")).unwrap();
    let mut command = Command::new(elephc_bin());
    command.arg("build").env("XDG_CACHE_HOME", fixture.0.join("cache-root"));
    command.env("ELEPHC_RUNTIME_CACHE_DIR", crate::shared_runtime_cache_dir());
    command.current_dir(&fixture.0);
    command.args(["--web", "--web-lifecycle=application", "--strict-php", "--web-handler=Runner::run"]).arg(&php);
    let output = crate::output_with_requested_eval(&mut command).expect("failed to spawn elephc");
    (fixture, output)
}

/// A request value that reaches the handler's constructor through a function parameter, filled
/// by a caller from the request, cannot be rebuilt per request: the build fails and names it.
#[test]
fn request_input_reaching_the_handler_through_a_parameter_fails_the_build() {
    let (_fixture, output) = build_request_runner(
        "web_application_runner_param_request",
        "function makeRunner(Req $r): Runner { return new CtorRunner($r); }\nexit(makeRunner(Req::fromGlobals())->run());\n",
    );
    let said = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("web handler:") && said.contains("parameter $r"), "{said}");
}

/// A variable assigned several times, one assignment computed from the request, fails the build.
#[test]
fn reassigned_request_variable_fails_the_build() {
    let (_fixture, output) = build_request_runner(
        "web_application_runner_reassigned_request",
        "$r = new Req([]);\nif ($argc > 5) { $r = Req::fromGlobals(); }\nexit((new CtorRunner($r))->run());\n",
    );
    let said = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("assigned several times"), "{said}");
}

/// A parameter whose callers pass request-independent values (the application) stays
/// application-scoped while the inline request argument is rebuilt, as for a real runtime
/// factory taking the kernel as a parameter.
#[test]
fn independent_parameter_stays_application_scoped() {
    let (fixture, output) = build_request_runner(
        "web_application_runner_param_kernel",
        "function makeRunner(Heavy $h): Runner { return new CtorRunner(Req::fromGlobals(), $h); }\nexit(makeRunner(new Heavy())->run());\n",
    );
    assert!(output.status.success(), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&fixture.0.join("app"), &addr, "1");
    assert_eq!(body(&addr, "/?q=a"), "q=a hits=1");
    assert_eq!(body(&addr, "/?q=b"), "q=b hits=2");
}

/// A bootstrap that keys on `$_SERVER['SCRIPT_FILENAME']` (a runtime loader returns at once
/// when it is empty) sees the entry script, as under php-cli, so the runner is registered and
/// the worker serves.
#[test]
fn bootstrap_sees_the_entry_script_like_php_cli() {
    let (fixture, output) = build_request_runner(
        "web_application_runner_script_filename",
        "if (empty($_SERVER['SCRIPT_FILENAME']) || !str_ends_with($_SERVER['SCRIPT_FILENAME'], 'app.php') || $_SERVER['PHP_SELF'] !== $_SERVER['SCRIPT_FILENAME']) { return; }\nexit((new CtorRunner(Req::fromGlobals()))->run());\n",
    );
    assert!(output.status.success(), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&fixture.0.join("app"), &addr, "1");
    assert_eq!(body(&addr, "/?q=a"), "q=a hits=0");
}

/// A runtime object built once at bootstrap resolves the request through a cached property
/// (`$this->request ??= ...`), as a framework runtime does: every request must still be served
/// its own request, because the slot is reset before the handler is rebuilt.
#[test]
fn request_cached_in_a_runtime_property_is_reset_per_request() {
    let (fixture, output) = build_request_runner(
        "web_application_runner_cached_property",
        "class Runtime {\n    private ?Req $request = null;\n    private int $built = 0;\n    protected function resolve(): Req { return $this->request ??= Req::fromGlobals(); }\n    public function runner(): Runner { return new CtorRunner($this->resolve(), new Heavy()); }\n}\nexit((new Runtime())->runner()->run());\n",
    );
    assert!(output.status.success(), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&fixture.0.join("app"), &addr, "1");
    assert_eq!(body(&addr, "/?q=a"), "q=a hits=1");
    // The request follows the request; the request-independent `Heavy` stays application-scoped.
    assert_eq!(body(&addr, "/?q=b"), "q=b hits=2");
}

/// The same cache held in a `static` variable of a function is re-initialized for each request.
#[test]
fn request_cached_in_a_static_variable_is_reset_per_request() {
    let (fixture, output) = build_request_runner(
        "web_application_runner_cached_static_var",
        "function resolveRequest(): Req { static $cached = null; if ($cached === null) { $cached = Req::fromGlobals(); } return $cached; }\nexit((new CtorRunner(resolveRequest()))->run());\n",
    );
    assert!(output.status.success(), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&fixture.0.join("app"), &addr, "1");
    assert_eq!(body(&addr, "/?q=a"), "q=a hits=0");
    assert_eq!(body(&addr, "/?q=b"), "q=b hits=0");
}

/// The same cache held in a static property is reset for each request.
#[test]
fn request_cached_in_a_static_property_is_reset_per_request() {
    let (fixture, output) = build_request_runner(
        "web_application_runner_cached_static_prop",
        "class Holder {\n    public static ?Req $request = null;\n    public static function get(): Req { return self::$request ??= Req::fromGlobals(); }\n}\nclass Maker {\n    public function make(): Runner { return new CtorRunner(Holder::get()); }\n}\nexit((new Maker())->make()->run());\n",
    );
    assert!(output.status.success(), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&fixture.0.join("app"), &addr, "1");
    assert_eq!(body(&addr, "/?q=a"), "q=a hits=0");
    assert_eq!(body(&addr, "/?q=b"), "q=b hits=0");
}

/// Prelude of the reset fixtures below: a runner printing the request and a state note.
const PROBE_RUNNER: &str = "final class ProbeRunner implements Runner {\n    public function __construct(private Req $request) {}\n    public function run(): int { echo 'q=', $this->request->query['q'] ?? '-', ' ', $this->request->query['state'] ?? '?', ' destroyed=', Dtor::$destroyed; return 0; }\n}\nfinal class Dtor { public static int $destroyed = 0; public function __construct(public string $tag = '') {} public function __destruct() { self::$destroyed++; } }\n";

/// The Symfony shape: a `readonly` typed property with no default caching the request. It cannot
/// be assigned twice, so the reset must return it to the uninitialized state.
#[test]
fn request_cached_in_a_readonly_property_is_reset_per_request() {
    let (fixture, output) = build_request_runner(
        "web_application_runner_cached_readonly",
        &format!("{PROBE_RUNNER}class Runtime {{\n    private readonly Req $request;\n    protected function resolve(): Req {{ return $this->request ??= Req::fromGlobals(); }}\n    public function runner(): Runner {{ return new ProbeRunner($this->resolve()); }}\n}}\nexit((new Runtime())->runner()->run());\n"),
    );
    assert!(output.status.success(), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&fixture.0.join("app"), &addr, "1");
    assert!(body(&addr, "/?q=a").starts_with("q=a "));
    assert!(body(&addr, "/?q=b").starts_with("q=b "));
    assert!(body(&addr, "/?q=c").starts_with("q=c "));
}

/// A typed, non-readonly property with no default reads as uninitialized at the start of each
/// request (`isset` is false), and `??=` refills it.
#[test]
fn typed_property_without_default_is_uninitialized_again_each_request() {
    let (fixture, output) = build_request_runner(
        "web_application_runner_cached_typed_property",
        &format!("{PROBE_RUNNER}class Runtime {{\n    private Req $request;\n    protected function resolve(): Req {{\n        $was = isset($this->request) ? 'cached' : 'fresh';\n        $request = $this->request ??= Req::fromGlobals();\n        return new Req($request->query + ['state' => $was]);\n    }}\n    public function runner(): Runner {{ return new ProbeRunner($this->resolve()); }}\n}}\nexit((new Runtime())->runner()->run());\n"),
    );
    assert!(output.status.success(), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&fixture.0.join("app"), &addr, "1");
    assert!(body(&addr, "/?q=a").starts_with("q=a fresh"));
    assert!(body(&addr, "/?q=b").starts_with("q=b fresh"));
}

/// A readonly property holding an object with a destructor: the reset releases it through the
/// ordinary path, so each earlier request's object is destroyed exactly once.
#[test]
fn reset_readonly_property_destroys_the_previous_object_once() {
    let (fixture, output) = build_request_runner(
        "web_application_runner_cached_destructor",
        &format!("{PROBE_RUNNER}class Runtime {{\n    private readonly Dtor $held;\n    protected function resolve(): Req {{\n        $held = $this->held ??= new Dtor($_GET['q'] ?? '-');\n        return new Req(['q' => $held->tag]);\n    }}\n    public function runner(): Runner {{ return new ProbeRunner($this->resolve()); }}\n}}\nexit((new Runtime())->runner()->run());\n"),
    );
    assert!(output.status.success(), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&fixture.0.join("app"), &addr, "1");
    // Request k finds the objects of the bootstrap and of requests 1..k-1 destroyed, each once.
    assert_eq!(body(&addr, "/?q=a"), "q=a ? destroyed=1");
    assert_eq!(body(&addr, "/?q=b"), "q=b ? destroyed=2");
    assert_eq!(body(&addr, "/?q=c"), "q=c ? destroyed=3");
}

/// The debug-build safety net: a cache the reset does not reach (here a static written by a
/// method reached only through `call_user_func`) hands a later request the object an earlier one
/// already got, which fails that request instead of serving stale data.
#[test]
fn debug_net_fails_a_request_served_a_cached_object() {
    if !cfg!(debug_assertions) {
        return;
    }
    let (fixture, output) = build_request_runner(
        "web_application_runner_untraced_cache",
        "class Runtime {\n    private static ?Req $cache = null;\n    public function fill(array $query): Req { return self::$cache ??= new Req($query); }\n    protected function resolve(): Req { return call_user_func([$this, 'fill'], $_GET); }\n    public function runner(): Runner { return new CtorRunner($this->resolve()); }\n}\nexit((new Runtime())->runner()->run());\n",
    );
    assert!(output.status.success(), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&fixture.0.join("app"), &addr, "1");
    let response = http_get(&addr, "/?q=a");
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(!response.contains("q=a"), "{response}");
}

/// Under a declared handler `$_SERVER` follows php-fpm's order (environment, request keys ending
/// in `PHP_SELF`, `REQUEST_TIME_FLOAT`, `REQUEST_TIME`, then the entry's boot additions), a request
/// key wins over an environment entry of the same name, `$_ENV` keeps the boot additions, and
/// nothing a request writes to either reaches the next one.
///
/// Order measured on `php-fpm` 8.5 with `clear_env = no`: environment first, FastCGI params next,
/// then `PHP_SELF,REQUEST_TIME_FLOAT,REQUEST_TIME`.
#[test]
fn server_and_env_keep_fpm_order_and_boot_additions_without_leaking() {
    let fixture = Fixture(make_test_dir("web_application_runner_superglobal_order"));
    let source = r#"<?php
namespace Symfony\Component\Runtime {
    interface RunnerInterface { public function run(): int; }
}
namespace App {
    final class Runner implements \Symfony\Component\Runtime\RunnerInterface {
        public function run(): int {
            $keys = array_keys($_SERVER);
            $position = array_flip($keys);
            echo 'order=', (int) ($position['ELEPHC_T_ENV'] < $position['REQUEST_METHOD']),
                (int) ($position['SERVER_SOFTWARE'] < $position['REQUEST_METHOD']),
                ' tail=', implode(',', array_slice($keys, -5)),
                ' software=', $_SERVER['SERVER_SOFTWARE'],
                ' proxy=', (int) isset($_SERVER['HTTP_PROXY']),
                ' env=', $_ENV['ELEPHC_T_ENV'], ':', $_ENV['BOOT_ENV'] ?? '-',
                ' boot=', $_SERVER['BOOT_ADD'] ?? '-',
                ' leak=', $_SERVER['LEAK'] ?? '-', $_ENV['LEAK'] ?? '-';
            $_SERVER['LEAK'] = 's';
            $_ENV['LEAK'] = 'e';
            $_ENV['BOOT_ENV'] = 'changed';
            return 0;
        }
    }
}
namespace {
    $_SERVER['BOOT_ADD'] = 'added';
    $_ENV['BOOT_ENV'] = 'booted';
    exit((new \App\Runner())->run());
}
"#;
    let binary = compile_web_with_flags(
        &fixture.0,
        source,
        "app",
        &["--web-lifecycle=application", "--strict-php", &format!("--web-handler={HANDLER}")],
    );
    let addr = format!("127.0.0.1:{}", free_port());
    let _server: ServerGuard = Command::new(&binary)
        .env("ELEPHC_T_ENV", "from-env")
        .env("SERVER_SOFTWARE", "from-env")
        .env("HTTP_PROXY", "from-env")
        .arg("--listen").arg(&addr)
        .arg("--workers").arg("1")
        .spawn_group()
        .expect("failed to spawn web server");
    wait_until_ready(&addr);
    let expected = "order=11 tail=PHP_SELF,REQUEST_TIME_FLOAT,REQUEST_TIME,PATH_TRANSLATED,BOOT_ADD \
         software=elephc proxy=0 env=from-env:booted boot=added leak=--";
    assert_eq!(body(&addr, "/?a=1"), expected);
    assert_eq!(body(&addr, "/?a=2"), expected, "a request leaked into the next one");
}

/// Without `E` in `variables_order` php leaves `$_ENV` empty (measured on `php -S`), in both
/// lifecycles: only what the program writes is there, while `getenv()` still reads the environment.
#[test]
fn env_is_not_filled_without_e_in_variables_order() {
    let classic = r#"<?php
echo 'env=', count($_ENV), ' filter=', var_export(filter_input(INPUT_ENV, 'ELEPHC_T_ENV'), true),
    ' get=', getenv('ELEPHC_T_ENV');
"#;
    let application = r#"<?php
namespace Symfony\Component\Runtime {
    interface RunnerInterface { public function run(): int; }
}
namespace App {
    final class Runner implements \Symfony\Component\Runtime\RunnerInterface {
        public function run(): int {
            echo 'env=', implode(',', array_keys($_ENV)), ':', $_ENV['BOOT_ENV'],
                ' get=', getenv('ELEPHC_T_ENV');
            return 0;
        }
    }
}
namespace {
    $_ENV['BOOT_ENV'] = 'booted';
    exit((new \App\Runner())->run());
}
"#;
    let handler = format!("--web-handler={HANDLER}");
    let cases: [(&str, &str, &[&str], &str); 2] = [
        ("web_env_order_classic", classic, &[], "env=0 filter=NULL get=from-env"),
        (
            "web_env_order_application",
            application,
            &["--web-lifecycle=application", &handler],
            "env=BOOT_ENV:booted get=from-env",
        ),
    ];
    for (name, source, lifecycle, expected) in cases {
        let fixture = Fixture(make_test_dir(name));
        let mut flags = vec!["--ini", "variables_order=GPCS"];
        flags.extend_from_slice(lifecycle);
        let binary = compile_web_with_flags(&fixture.0, source, "app", &flags);
        let addr = format!("127.0.0.1:{}", free_port());
        let _server: ServerGuard = Command::new(&binary)
            .env("ELEPHC_T_ENV", "from-env")
            .arg("--listen").arg(&addr)
            .arg("--workers").arg("1")
            .spawn_group()
            .expect("failed to spawn web server");
        wait_until_ready(&addr);
        assert_eq!(body(&addr, "/"), expected, "{name}");
        assert_eq!(body(&addr, "/"), expected, "{name}: second request");
    }
}
