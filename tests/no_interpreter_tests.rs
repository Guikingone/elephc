//! Purpose:
//! End-to-end tests for the interpreter not being linked: a build that links no interpreter (the eval bridge).
//!
//! Called from:
//! - `cargo test --test no_interpreter_tests` through Rust's test harness.
//!
//! Key details:
//! - Every test drives the elephc CLI (CARGO_BIN_EXE_elephc) as a subprocess in an isolated temp
//!   dir, like `opcache_preload_tests`. Host-target only.
//! - Runtime-include behaviour is compared against reference php: the value of an include, the
//!   `_once` answers and the two failed-open warnings. The one normalization is php's
//!   `(include_path='…')` suffix, which depends on the php installation and which elephc (having no
//!   include_path) does not print.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_ID: AtomicUsize = AtomicUsize::new(0);

fn make_test_dir(prefix: &str) -> PathBuf {
    let id = TEST_ID.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("{}_{}_{}", prefix, std::process::id(), id));
    fs::create_dir_all(&dir).unwrap();
    crate::scratch::guard(dir.canonicalize().unwrap())
}

fn elephc_bin() -> String {
    std::env::var("CARGO_BIN_EXE_elephc").unwrap_or_else(|_| {
        let mut path = std::env::current_exe().expect("failed to resolve current test binary");
        path.pop();
        if path.ends_with("deps") {
            path.pop();
        }
        path.join("elephc").to_string_lossy().into_owned()
    })
}

/// Compiles `main.php` of `dir` with `flags`; returns the compiler's output.
fn compile(dir: &Path, flags: &[&str]) -> Output {
    let mut cmd = Command::new(elephc_bin());
    cmd.arg("build");
    cmd.env("XDG_CACHE_HOME", dir.join("cache-root"));
    cmd.current_dir(dir);
    // `@never-link-interpreter` in a test's flags pins the native include table: the project's own
    // computed include/eval must not link the interpreter (`ELEPHC_NEVER_LINK_INTERPRETER`).
    if flags.contains(&"@never-link-interpreter") {
        cmd.env("ELEPHC_NEVER_LINK_INTERPRETER", "1");
    }
    cmd.args(flags.iter().filter(|flag| **flag != "@never-link-interpreter"));
    cmd.arg("--php-version").arg("8.5");
    cmd.arg(dir.join("main.php"));
    cmd.output().expect("failed to spawn elephc")
}

fn compile_ok(dir: &Path, flags: &[&str]) {
    let output = compile(dir, flags);
    assert!(
        output.status.success(),
        "elephc failed with {flags:?}:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn run(dir: &Path) -> Output {
    Command::new(dir.join("main")).current_dir(dir).output().expect("failed to run main")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

// Every Reflection object and literal eval is answered natively now; a class file the compiler
// refuses, handed to the runtime autoloader, is what still needs the interpreter.
#[test]
fn no_interpreter_refuses_to_link_the_bridge_and_lists_every_reason() {
    let dir = make_test_dir("cw_refuse");
    // The checker refuses `strlen(1, 2, 3)`, so the class file is handed to the runtime
    // autoloader, which only the interpreter can run. The class is the project's, declared to
    // Composer; the autoloader is Composer's, a dependency's: the project's own computed include
    // would link the interpreter by itself.
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("vendor")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("src/Lib.php"),
        "<?php\nnamespace App;\nclass Lib {\n    public function hi(): string { return 'lib'; }\n    public function bad(): int { return strlen(1, 2, 3); }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/autoload.php"),
        "<?php\nspl_autoload_register(function (string $class): void { require __DIR__ . '/../src/' . substr($class, 4) . '.php'; });\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
require __DIR__ . '/vendor/autoload.php';
echo (new App\Lib())->hi(), "\n";
"#,
    )
    .unwrap();
    // A default build links no interpreter: a program that still needs it fails with the reasons
    // (there is no second compilation with the interpreter linked), and leaves no binary.
    let refused = compile(&dir, &[]);
    assert!(!refused.status.success(), "a program that needs the interpreter must not build");
    assert!(!dir.join("main").exists(), "no binary may be left behind");
    let stdout = text(&refused.stdout);
    assert!(stdout.contains("error: the program still needs the interpreter"), "{stdout}");
    assert!(stdout.contains("Lib.php"), "the reason must name the file:\n{stdout}");
    assert!(!text(&refused.stdout).contains("note: the program needs the interpreter"));

    // `--with-eval` asks for the interpreter explicitly, and the program runs.
    let linked = compile(&dir, &["--with-eval"]);
    assert!(linked.status.success(), "{}{}", text(&linked.stdout), text(&linked.stderr));
    assert_eq!(text(&run(&dir).stdout), "lib\n");
}

#[test]
fn no_interpreter_non_literal_eval_raises_a_runtime_error() {
    let dir = make_test_dir("cw_eval");
    fs::write(
        dir.join("main.php"),
        r#"<?php
$code = $argc > 5 ? "return 1;" : "return 2;";
try {
    $r = eval($code);
    echo "got $r\n";
} catch (Error $e) {
    echo get_class($e), ": ", $e->getMessage(), "\n";
}
$literal = eval('return 6 * 7;');
echo "literal $literal\n";
echo "done\n";
"#,
    )
    .unwrap();
    // A default build cannot run the computed string: it fails, naming the site and the hint,
    // instead of compiling an eval() that raises at run time.
    let refused = compile(&dir, &["@never-link-interpreter"]);
    assert_refused_with_eval_hint(&dir, &refused, "main.php:4");
    // `--with-eval` links the interpreter, which evaluates it (`php -n` prints the same).
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), "got 2\nliteral 42\ndone\n");
}

/// A dependency's `eval()` of a computed string compiles to php's runtime `Error`, not a build
/// refusal: a framework's container, lazy-proxy and Twig caches carry such sites, and a
/// production build never reaches them. The project's own computed `eval()` still fails the
/// build with the `--with-eval` hint (see the test above).
#[test]
fn no_interpreter_compiles_a_dependency_computed_eval_to_a_runtime_error() {
    let dir = make_test_dir("cw_eval_vendor");
    fs::create_dir_all(dir.join("vendor/pkg")).unwrap();
    fs::write(
        dir.join("composer.json"),
        r#"{"autoload":{"files":["vendor/pkg/code.php"]}}"#,
    )
    .unwrap();
    fs::write(
        dir.join("vendor/pkg/code.php"),
        "<?php\nfunction vendor_eval(string $source): mixed { return eval($source); }\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
require __DIR__ . '/vendor/pkg/code.php';
if ($argc > 5) {
    echo vendor_eval('return 1;'), "\n";
}
echo "ok\n";
"#,
    )
    .unwrap();
    compile_ok(&dir, &[]);
    assert_eq!(text(&run(&dir).stdout), "ok\n");

    // The same program reaching the site reports php's Error instead of running the string.
    fs::write(
        dir.join("main.php"),
        r#"<?php
require __DIR__ . '/vendor/pkg/code.php';
echo "before\n";
try { vendor_eval('return 1;'); } catch (Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
"#,
    )
    .unwrap();
    compile_ok(&dir, &[]);
    assert_eq!(
        text(&run(&dir).stdout),
        "before\nError: eval() is not available in a build without the interpreter\n"
    );
}

/// Whether the binary of `dir` carries the interpreter.
fn links_interpreter(dir: &Path) -> bool {
    let binary = fs::read(dir.join("main")).unwrap();
    ["elephc_magician", "__elephc_eval_execute"]
        .iter()
        .any(|needle| binary.windows(needle.len()).any(|window| window == needle.as_bytes()))
}

/// A default build links no interpreter when nothing needs one: no flag is needed for it.
#[test]
fn default_build_links_no_interpreter_when_nothing_needs_it() {
    let dir = make_test_dir("cw_default_closed");
    fs::write(
        dir.join("main.php"),
        "<?php\nclass A { public function hi(): string { return 'hi'; } }\n$n = $argc > 5 ? 'B' : 'A';\necho (new $n)->hi(), \"\\n\";\necho eval('return 6 * 7;'), \"\\n\";\n",
    )
    .unwrap();
    let output = compile(&dir, &[]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(!text(&output.stdout).contains("needs the interpreter"), "{}", text(&output.stdout));
    assert_eq!(text(&run(&dir).stdout), "hi\n42\n");
    assert!(!links_interpreter(&dir), "a literal eval and a dynamic new need no interpreter");

    // `--with-eval` still links it on request.
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), "hi\n42\n");
    assert!(links_interpreter(&dir));
}

/// A dependency's computed eval does not link the interpreter: in a default build it raises php's
/// `Error` if a path ever reaches it, the way a framework's proxy generators sit unused once their
/// output is cached. The project's own computed eval does link it.
#[test]
fn default_build_links_the_interpreter_for_the_projects_eval_only() {
    let dir = make_test_dir("cw_default_vendor_eval");
    fs::create_dir_all(dir.join("vendor/acme/gen")).unwrap();
    fs::write(
        dir.join("vendor/acme/gen/Gen.php"),
        "<?php\nclass Gen { public static function run(string $code): mixed { return eval($code); } }\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/acme/gen/Gen.php';\ntry { echo Gen::run('return 1;'), \"\\n\"; } catch (\\Error $e) { echo $e->getMessage(), \"\\n\"; }\n",
    )
    .unwrap();
    let refused = compile(&dir, &[]);
    assert_refused_with_eval_hint(&dir, &refused, "vendor/acme/gen/Gen.php:2");
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), "1\n");
    assert!(links_interpreter(&dir), "--with-eval covers a dependency's eval");

    fs::create_dir_all(dir.join("src")).unwrap();
    fs::rename(dir.join("vendor/acme/gen/Gen.php"), dir.join("src/Gen.php")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/src/Gen.php';\ntry { echo Gen::run('return 1;'), \"\\n\"; } catch (\\Error $e) { echo $e->getMessage(), \"\\n\"; }\n",
    )
    .unwrap();
    // The `--with-eval` build above left its binary: a refused build must leave none.
    fs::remove_file(dir.join("main")).unwrap();
    let refused = compile(&dir, &[]);
    assert_refused_with_eval_hint(&dir, &refused, "src/Gen.php:2");
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), "1\n");
    assert!(links_interpreter(&dir), "the project's own computed eval needs the flag too");
}

/// The project's own include of a computed path can reach any file, run in the caller's scope, so
/// a default build links the interpreter for it and the program runs as php runs it. A
/// dependency's computed include keeps the build closed.
#[test]
fn default_build_links_the_interpreter_for_the_projects_computed_include_only() {
    let dir = make_test_dir("cw_default_include");
    fs::write(dir.join("payload.php"), "<?php\necho 'hello ';\nfunction payload_loaded(): string { return 'loaded'; }\n").unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\n$file = __DIR__ . '/' . ($argc > 5 ? 'none' : 'payload') . '.php';\nrequire $file;\necho payload_loaded(), \"\\n\";\n",
    )
    .unwrap();
    let expected = php_stdout(&dir);
    assert_eq!(expected, "hello loaded\n");
    // The path is a run-time variable, so no finite set of files bounds it: a default build fails
    // with the site and the hint instead of linking the interpreter or missing the file.
    let refused = compile(&dir, &[]);
    assert_refused_with_eval_hint(&dir, &refused, "main.php:3");
    assert!(text(&refused.stdout).contains("include of a computed path"), "{}", text(&refused.stdout));
    // `--with-eval` runs the include in the interpreter, as php runs it.
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), expected);
    assert!(links_interpreter(&dir));

    // The same include from a dependency is answered from the build without the interpreter, which compiles the
    // project's data files (a Composer project) as include units.
    fs::write(dir.join("composer.json"), "{}").unwrap();
    fs::create_dir_all(dir.join("vendor/acme/conf")).unwrap();
    fs::write(dir.join("vendor/acme/conf/data.php"), "<?php\nreturn ['answer' => 42];\n").unwrap();
    fs::write(
        dir.join("vendor/acme/conf/Loader.php"),
        "<?php\nclass Loader { public static function load(string $name): array { return require __DIR__ . '/' . $name . '.php'; } }\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/acme/conf/Loader.php';\necho Loader::load($argc > 5 ? 'none' : 'data')['answer'], \"\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &[]);
    assert_eq!(text(&run(&dir).stdout), "42\n");
    assert!(!links_interpreter(&dir), "a dependency's computed include keeps the build closed");

    // A path the compiler folds is no computed one, `dirname()` included (`bin/console` requires
    // `dirname(__DIR__).'/vendor/autoload_runtime.php'`).
    fs::create_dir_all(dir.join("conf")).unwrap();
    fs::write(dir.join("conf/data.php"), "<?php\nreturn 7;\n").unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nfunction load() { return require dirname(__DIR__ . '/sub') . '/conf/data.php'; }\nif ($argc > 0) { echo load(), \"\\n\"; }\n",
    )
    .unwrap();
    let output = compile(&dir, &[]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(!text(&output.stderr).contains("note: the interpreter"), "{}", text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
    assert!(!links_interpreter(&dir), "a folded dirname() path keeps the build closed");
}

/// Laravel's stock `public/index.php` includes its maintenance file through a variable its `if`
/// condition binds to a literal path: that include reaches one known file, so the build stays
/// closed, and with the file absent the program runs as php runs it.
#[test]
fn default_build_stays_closed_for_an_include_of_a_path_the_condition_binds() {
    let dir = make_test_dir("cw_condition_bound_include");
    fs::write(
        dir.join("main.php"),
        "<?php\nif (file_exists($maintenance = __DIR__.'/../storage/framework/maintenance.php')) {\n    require $maintenance;\n}\necho \"ok\\n\";\n",
    )
    .unwrap();
    let output = compile(&dir, &[]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(!text(&output.stderr).contains("interpreter"), "{}", text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
    assert!(!links_interpreter(&dir), "an include of a condition-bound literal path keeps the build closed");
}

/// The files beside the `opcache.preload` script are the framework's generated code, not the
/// project's: Symfony's dumped container loads its factories with `require $this->containerDir.'/'.$file`, which the
/// build without the interpreter answers from the units it compiled for the preload. Counted as the project's own
/// computed include, it linked the interpreter into every Symfony build.
#[test]
fn default_build_stays_closed_for_a_computed_include_the_preload_brings_in() {
    let dir = make_test_dir("cw_preload_include");
    fs::create_dir_all(dir.join("cache")).unwrap();
    fs::write(
        dir.join("cache/Container.php"),
        "<?php\nclass Container {\n    public string $dir = __DIR__;\n    public function load(string $file) { return require $this->dir . '/' . $file; }\n}\n",
    )
    .unwrap();
    fs::write(dir.join("cache/factory.php"), "<?php\nreturn 'factory';\n").unwrap();
    fs::write(
        dir.join("cache/preload.php"),
        "<?php\nrequire __DIR__ . '/Container.php';\nopcache_compile_file(__DIR__ . '/factory.php');\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\n$c = new Container();\necho $c->load($argc > 5 ? 'none.php' : 'factory.php'), \"\\n\";\n",
    )
    .unwrap();
    let preload = format!("opcache.preload={}", dir.join("cache/preload.php").display());
    let output = compile(&dir, &["--ini", "opcache.enable_cli=1", "--ini", &preload]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert!(!text(&output.stderr).contains("note: the interpreter"), "{}", text(&output.stderr));
    assert!(!links_interpreter(&dir), "the preload's computed include linked the interpreter");
    let php = Command::new("php")
        .args(["-d", "display_errors=stderr", "-d", "opcache.enable_cli=1", "-d", &preload])
        .arg(dir.join("main.php"))
        .current_dir(&dir)
        .output()
        .expect("php must be installed to pin the reference behaviour");
    assert_eq!(text(&php.stdout), "factory\n", "{}", text(&php.stderr));
    assert_eq!(text(&run(&dir).stdout), "factory\n");
}

/// An application's preload script at the project root requires Symfony's generated one: the
/// container beside the latter is still generated code, though the root holds the entry too.
#[test]
fn default_build_stays_closed_when_a_root_preload_requires_the_generated_one() {
    let dir = make_test_dir("cw_nested_preload_include");
    fs::create_dir_all(dir.join("cache")).unwrap();
    fs::write(
        dir.join("cache/Container.php"),
        "<?php\nclass Container {\n    public string $dir = __DIR__;\n    public function load(string $file) { return require $this->dir . '/' . $file; }\n}\n",
    )
    .unwrap();
    fs::write(dir.join("cache/factory.php"), "<?php\nreturn 'factory';\n").unwrap();
    fs::write(
        dir.join("cache/preload.php"),
        "<?php\nrequire __DIR__ . '/Container.php';\nopcache_compile_file(__DIR__ . '/factory.php');\n",
    )
    .unwrap();
    fs::write(dir.join("preload.php"), "<?php\nrequire __DIR__ . '/cache/preload.php';\n").unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\n$c = new Container();\necho $c->load($argc > 5 ? 'none.php' : 'factory.php'), \"\\n\";\n",
    )
    .unwrap();
    let preload = format!("opcache.preload={}", dir.join("preload.php").display());
    let output = compile(&dir, &["--ini", "opcache.enable_cli=1", "--ini", &preload]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert!(!links_interpreter(&dir), "the preload's computed include linked the interpreter");
    assert_eq!(text(&run(&dir).stdout), "factory\n");
}

const PRELOAD: &str = r#"<?php
require __DIR__ . '/decl.php';
opcache_compile_file(__DIR__ . '/ret.php');
"#;

const RET: &str = "<?php\nreturn ['a' => 1, 'b' => [2, 3]];\n";

const DECL: &str = "<?php\nnamespace T;\n\nclass Decl\n{\n    const X = 7;\n}\n";

/// The include probe. `$argc` keeps every path computed at run time so no include is resolved
/// statically. The declaration file is only reached by its constant: php (with no preload) would
/// print `int(1)` for its first include, which is exactly what a build without the interpreter must NOT repeat.
const MAIN: &str = r#"<?php
$dir = __DIR__;
$ret = $argc > 9 ? 'x.php' : 'ret.php';
var_dump(include $dir . '/' . $ret);
var_dump(include_once $dir . '/' . $ret);
var_dump(include_once $dir . '/' . $ret);
var_dump(@include $dir . '/nope-' . $argc . '.php');
var_dump(include $dir . '/nope-' . $argc . '.php');
var_dump(include_once $dir . '/nope-' . $argc . '.php');
echo "end\n";
require $dir . '/nope-' . $argc . '.php';
echo "unreachable\n";
"#;

fn include_fixture(prefix: &str) -> PathBuf {
    let dir = make_test_dir(prefix);
    fs::write(dir.join("main.php"), MAIN).unwrap();
    fs::write(dir.join("ret.php"), RET).unwrap();
    fs::write(dir.join("decl.php"), DECL).unwrap();
    fs::write(dir.join("preload.php"), PRELOAD).unwrap();
    dir
}

fn closed_flags(dir: &Path) -> Vec<String> {
    vec![
        "@never-link-interpreter".to_string(),
        "--ini".to_string(),
        "opcache.enable_cli=1".to_string(),
        "--ini".to_string(),
        format!("opcache.preload={}", dir.join("preload.php").display()),
    ]
}

/// Drops php's installation-dependent ` (include_path='…')` suffix.
fn without_include_path(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(" (include_path='") {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 1..];
        match tail.find("')") {
            Some(end) => rest = &tail[end + 2..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[test]
fn no_interpreter_runtime_include_runs_units_answers_once_and_fails_like_php() {
    let dir = include_fixture("cw_include");
    let mut flags = closed_flags(&dir);
    flags.extend(["--ini".to_string(), "display_errors=stderr".to_string()]);
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    compile_ok(&dir, &flags);
    let ours = run(&dir);

    let php = Command::new("php")
        .args(["-d", "display_errors=stderr", "-d", "log_errors=0", "-d", "html_errors=0"])
        .arg(dir.join("main.php"))
        .current_dir(&dir)
        .output()
        .expect("php must be installed to pin the reference behaviour");

    // The values: a compiled unit's return value, then `true` twice for `_once`, false for the
    // failed includes (the first silenced). Both sides display diagnostics, the warnings and the
    // failed `require`'s uncaught `Error`, on stderr, so stdout holds the values alone.
    let values = text(&ours.stdout);
    assert_eq!(values, text(&php.stdout), "stdout differs from php");
    assert!(values.starts_with("array(2) {"));

    // The warnings: same text, php's include_path suffix aside, in the same order.
    let theirs = without_include_path(&text(&php.stderr));
    let warnings = |stream: &str| -> Vec<String> {
        stream
            .lines()
            .filter(|line| line.starts_with("Warning: "))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(warnings(&text(&ours.stderr)), warnings(&theirs), "warnings differ from php");
    assert_eq!(warnings(&theirs).len(), 5, "{theirs}");

    // `require` of a missing file is fatal in both, with php's message.
    let missing = format!("Failed opening required '{}/nope-1.php'", dir.display());
    assert!(
        text(&ours.stderr).contains(&format!("Fatal error: Uncaught Error: {missing}")),
        "{}",
        text(&ours.stderr)
    );
    assert!(theirs.contains(&format!("Fatal error: Uncaught Error: {missing}")));
    assert_eq!(ours.status.code(), php.status.code());
    assert!(!text(&ours.stdout).contains("unreachable"));
}

/// The failed `require`'s warnings and uncaught `Error` follow `display_errors` like php: stdout
/// by default, stderr for `stderr`, nowhere for `0`; the values on stdout stay the same.
#[test]
fn no_interpreter_failed_require_follows_the_three_display_modes() {
    let dir = include_fixture("cw_include_modes");
    let missing = format!("Failed opening required '{}/nope-1.php'", dir.display());
    let run_mode = |mode: Option<&str>| {
        let mut flags = closed_flags(&dir);
        if let Some(mode) = mode {
            flags.extend(["--ini".to_string(), format!("display_errors={mode}")]);
        }
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        compile_ok(&dir, &flags);
        run(&dir)
    };
    let off = run_mode(Some("0"));
    let values = text(&off.stdout);
    assert!(values.starts_with("array(2) {"), "{values}");
    assert_eq!(text(&off.stderr), "");
    assert_eq!(off.status.code(), Some(255));

    let default = run_mode(None);
    let shown = text(&default.stdout);
    assert!(shown.starts_with("array(2) {"), "{shown}");
    assert!(shown.contains("\nWarning: "), "{shown}");
    assert!(shown.contains(&format!("\n\nFatal error: Uncaught Error: {missing}")), "{shown}");
    assert_eq!(text(&default.stderr), "");
    assert_eq!(default.status.code(), Some(255));

    let stderr_mode = run_mode(Some("stderr"));
    assert_eq!(text(&stderr_mode.stdout), values);
    let err = text(&stderr_mode.stderr);
    assert!(err.contains("Warning: ") && err.contains(&format!("Fatal error: Uncaught Error: {missing}")), "{err}");
    assert_eq!(stderr_mode.status.code(), Some(255));
}

#[test]
fn no_interpreter_include_of_a_declaration_file_runs_nothing() {
    let dir = make_test_dir("cw_decl");
    fs::write(
        dir.join("main.php"),
        r#"<?php
$file = __DIR__ . '/' . ($argc > 9 ? 'x.php' : 'decl.php');
var_dump(include_once $file);
var_dump(include_once $file);
echo \T\Decl::X, "\n";
"#,
    )
    .unwrap();
    fs::write(dir.join("decl.php"), DECL).unwrap();
    fs::write(
        dir.join("preload.php"),
        "<?php\nrequire __DIR__ . '/decl.php';\n",
    )
    .unwrap();
    let flags = closed_flags(&dir);
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    compile_ok(&dir, &flags);
    let output = run(&dir);
    // The preloaded file is already part of the binary: no redeclaration, `_once` says true.
    assert_eq!(text(&output.stdout), "bool(true)\nbool(true)\n7\n", "{}", text(&output.stderr));
}

/// A file only an autoload callback requires is not active until that callback runs: its class and
/// function do not exist before the first use (`class_exists(..., false)`, `function_exists()`),
/// the first use runs the loader (which includes the file, runs its top-level statements and
/// reaches its `class_alias()`), and the declarations exist afterwards. `php -n` prints the same:
/// `start bool(false) / bool(false) / use [load:Thing][top-of-file][end-of-file]7 bool(true) /
/// bool(true) / fn`.
#[test]
fn no_interpreter_file_only_a_loader_requires_activates_when_the_loader_runs() {
    let dir = make_test_dir("cw_loader_activation");
    fs::write(
        dir.join("main.php"),
        r#"<?php
spl_autoload_register(function (string $class): void {
    echo "[load:$class]";
    if ($class === 'Thing') {
        require __DIR__ . '/Thing.php';
    }
});
echo "start ";
var_dump(class_exists('Thing', false));
var_dump(function_exists('late_fn'));
echo "use ";
echo Thing::C, " ";
var_dump(class_exists('ThingAlias', false));
var_dump(function_exists('late_fn'));
echo late_fn(), "\n";
"#,
    )
    .unwrap();
    fs::write(
        dir.join("Thing.php"),
        r#"<?php
echo "[top-of-file]";
function late_fn() { return "fn"; }
class Thing { const C = 7; }
class_alias("Thing", "ThingAlias");
echo "[end-of-file]";
"#,
    )
    .unwrap();
    compile_ok(&dir, &[]);
    let output = run(&dir);
    assert_eq!(
        text(&output.stdout),
        "start bool(false)\nbool(false)\nuse [load:Thing][top-of-file][end-of-file]7 bool(true)\nbool(true)\nfn\n",
        "{}",
        text(&output.stderr)
    );
}

/// A class no loader can load is php's `Class "X" not found` Error, not a silent use of the
/// compiled declaration, even though the declaring file is part of the binary.
#[test]
fn no_interpreter_use_of_a_class_whose_file_nobody_includes_is_class_not_found() {
    let dir = make_test_dir("cw_loader_missing");
    fs::write(
        dir.join("main.php"),
        r#"<?php
spl_autoload_register(function (string $class): void {
    echo "[load:$class]";
    if ($class === 'Never') {
        require __DIR__ . '/Never.php';
    }
});
function never_called() { require __DIR__ . '/Other.php'; }
try {
    echo Other::C;
} catch (Error $e) {
    echo get_class($e), ": ", $e->getMessage(), "\n";
}
"#,
    )
    .unwrap();
    fs::write(dir.join("Never.php"), "<?php\nclass Never { const C = 1; }\n").unwrap();
    fs::write(dir.join("Other.php"), "<?php\nclass Other { const C = 2; }\n").unwrap();
    compile_ok(&dir, &[]);
    let output = run(&dir);
    assert_eq!(
        text(&output.stdout),
        "[load:Other]Error: Class \"Other\" not found\n",
        "{}",
        text(&output.stderr)
    );
}

/// A dynamic `function_exists($name)` reads the function's activation cell like the literal
/// call does: false before the loader requires the file that declares it, true after.
/// `php -n` prints `bool(false) 7 bool(true) bool(true)`.
#[test]
fn no_interpreter_dynamic_function_exists_follows_the_activation_cell() {
    let dir = make_test_dir("cw_dynamic_function_exists");
    fs::write(
        dir.join("main.php"),
        r#"<?php
spl_autoload_register(function (string $class): void {
    if ($class === 'Thing') {
        require __DIR__ . '/Thing.php';
    }
});
$n = $argc ? 'late_fn' : 'other';
var_dump(function_exists($n));
echo Thing::C, "\n";
var_dump(function_exists($n));
var_dump(function_exists(strtoupper($n)));
"#,
    )
    .unwrap();
    fs::write(
        dir.join("Thing.php"),
        "<?php\nfunction late_fn() { return 'fn'; }\nclass Thing { const C = 7; }\n",
    )
    .unwrap();
    compile_ok(&dir, &[]);
    let output = run(&dir);
    assert_eq!(
        text(&output.stdout),
        "bool(false)\n7\nbool(true)\nbool(true)\n",
        "{}",
        text(&output.stderr)
    );
}

/// A conditionally declared class that an included file's loop reaches twice fatals at its
/// statement the second time, naming the file that declares it (not the including file), as
/// `php -n` does: `Cannot redeclare class K (previously declared in .../k.php:6) in .../k.php on line 6`.
#[test]
fn no_interpreter_hoisted_conditional_class_redeclares_in_its_own_file() {
    let dir = make_test_dir("cw_conditional_source");
    fs::write(
        dir.join("main.php"),
        "<?php\necho \"start\\n\";\ninclude __DIR__ . '/k.php';\necho \"unreachable\\n\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("k.php"),
        "<?php\necho \"in k\\n\";\nforeach ([1, 2] as $i) {\n    echo \"pass $i\\n\";\n    if ($GLOBALS['argc']) {\n        class K {}\n    }\n}\n",
    )
    .unwrap();
    compile_ok(&dir, &[]);
    let output = run(&dir);
    let stdout = text(&output.stdout);
    assert!(stdout.starts_with("start\nin k\npass 1\npass 2\n"), "{stdout}");
    assert!(stdout.contains("Cannot redeclare class K (previously declared in "), "{stdout}");
    assert!(stdout.contains("k.php:6) in "), "{stdout}");
    assert!(stdout.contains("k.php on line 6"), "{stdout}");
    assert!(!stdout.contains("unreachable"), "{stdout}");
}

/// A class declared under a condition in a file that a plain `include` runs twice: each included
/// copy raises the same class cell and the second one fatals at its statement, after that file's
/// earlier output, as `php -n` does:
/// `Cannot redeclare class K (previously declared in .../k.php:4) in .../k.php on line 4`.
#[test]
fn no_interpreter_conditional_class_in_a_file_included_twice_redeclares() {
    let dir = make_test_dir("cw_conditional_twice");
    fs::write(
        dir.join("main.php"),
        "<?php\necho \"start\\n\";\ninclude __DIR__ . '/k.php';\necho \"second\\n\";\ninclude __DIR__ . '/k.php';\necho \"unreachable\\n\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("k.php"),
        "<?php\necho \"in k\\n\";\nif ($GLOBALS['argc']) {\n    class K {}\n}\n",
    )
    .unwrap();
    compile_ok(&dir, &[]);
    let output = run(&dir);
    let stdout = text(&output.stdout);
    assert!(stdout.starts_with("start\nin k\nsecond\nin k\n"), "{stdout}");
    assert!(stdout.contains("Cannot redeclare class K (previously declared in "), "{stdout}");
    assert!(stdout.contains("k.php:4) in "), "{stdout}");
    assert!(stdout.contains("k.php on line 4"), "{stdout}");
    assert!(!stdout.contains("unreachable"), "{stdout}");
}

/// A conditional class of a file that a nested include reaches (main includes `sub/mid.php`
/// twice, which `require_once`s `sub/k.php`) names its own file in the redeclaration fatal, never
/// the entry file: `php -n` prints
/// `Cannot redeclare class M (previously declared in .../sub/mid.php:5) in .../sub/mid.php on line 5`.
#[test]
fn no_interpreter_conditional_class_of_a_nested_include_names_its_own_file() {
    let dir = make_test_dir("cw_conditional_nested");
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\necho \"start\\n\";\nrequire __DIR__ . '/sub/mid.php';\nrequire __DIR__ . '/sub/mid.php';\necho \"unreachable\\n\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("sub/mid.php"),
        "<?php\necho \"mid\\n\";\nrequire_once __DIR__ . '/k.php';\nif ($GLOBALS['argc']) {\n    class M {}\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("sub/k.php"),
        "<?php\nif ($GLOBALS['argc']) {\n    class K {}\n}\n",
    )
    .unwrap();
    compile_ok(&dir, &[]);
    let output = run(&dir);
    let stdout = text(&output.stdout);
    assert!(stdout.starts_with("start\nmid\nmid\n"), "{stdout}");
    assert!(stdout.contains("Cannot redeclare class M (previously declared in "), "{stdout}");
    assert!(stdout.contains("sub/mid.php:5) in "), "{stdout}");
    assert!(stdout.contains("sub/mid.php on line 5"), "{stdout}");
    assert!(!stdout.contains("unreachable"), "{stdout}");
}

/// A class declared in an `else` branch of a file that a literal `require_once` splices and that
/// the autoloader also resolves (a `new` of the class) is spliced once, not twice: the second
/// copy was "Duplicate class declaration: Auth\EL" (Symfony's security-core `ExpressionLanguage`
/// shares its short name with the aliased class it extends). `php -n` prints `auth+base`.
#[test]
fn no_interpreter_conditional_class_required_and_autoloadable_is_spliced_once() {
    let dir = make_test_dir("cw_conditional_required_autoloaded");
    fs::create_dir_all(dir.join("Base")).unwrap();
    fs::create_dir_all(dir.join("Auth")).unwrap();
    fs::write(
        dir.join("Base/EL.php"),
        "<?php\nnamespace Base;\nclass EL { public function hi() { return \"base\"; } }\n",
    )
    .unwrap();
    fs::write(dir.join("Auth/Prov.php"), "<?php\nnamespace Auth;\nclass Prov {}\n").unwrap();
    fs::write(
        dir.join("Auth/EL.php"),
        "<?php\nnamespace Auth;\nuse Base\\EL as BaseEL;\nif (!class_exists(BaseEL::class)) {\n    throw new \\LogicException(\"no\");\n} else {\n    class_exists(Prov::class);\n    class EL extends BaseEL { public function hi() { return \"auth+\" . parent::hi(); } }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function ($c) { $f = __DIR__ . '/' . str_replace('\\\\', '/', $c) . '.php'; if (is_file($f)) require_once $f; });\nrequire_once __DIR__ . '/Auth/EL.php';\necho (new Auth\\EL)->hi(), \"\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &[]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), "auth+base\n");
}

/// The first-use guard's helper is compiler-internal: the `Class "X" not found` Error's trace
/// shows the PHP function that used the class and nothing above it, and its line is the
/// `new`'s. `php -n` prints `o`, then `Error: Class "Missing" not found line 7`, one frame, `f`.
#[test]
fn no_interpreter_class_not_found_trace_hides_the_guard_helper() {
    let dir = make_test_dir("cw_guard_trace");
    fs::write(
        dir.join("main.php"),
        r#"<?php
spl_autoload_register(function (string $class): void {
    if ($class === 'Other') {
        require __DIR__ . '/Other.php';
    }
});
function f() { return new Missing(); }
function g() { return Other::C; }
function unused() { require __DIR__ . '/Missing.php'; }
echo g(), "\n";
try { f(); } catch (Error $e) {
    echo get_class($e), ': ', $e->getMessage(), ' line ', $e->getLine(), "\n";
    echo count($e->getTrace()), ' ', $e->getTrace()[0]['function'], "\n";
}
"#,
    )
    .unwrap();
    fs::write(dir.join("Other.php"), "<?php\nclass Other { const C = 'o'; }\n").unwrap();
    fs::write(dir.join("Missing.php"), "<?php\nclass Missing {}\n").unwrap();
    compile_ok(&dir, &[]);
    let output = run(&dir);
    assert_eq!(
        text(&output.stdout),
        "o\nError: Class \"Missing\" not found line 7\n1 f\n",
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn no_interpreter_program_carries_no_interpreter_symbol() {
    let dir = include_fixture("cw_symbols");
    let mut flags = closed_flags(&dir);
    flags.push("--emit-asm".to_string());
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    compile_ok(&dir, &flags);
    let asm = fs::read_to_string(dir.join("main.s")).expect("assembly was emitted");
    for forbidden in [
        "__elephc_eval_execute",
        "__elephc_eval_include",
        "__elephc_eval_register",
        "__elephc_eval_call",
        "elephc_magician",
        "magician",
    ] {
        assert!(!asm.contains(forbidden), "no-interpreter assembly mentions {forbidden}");
    }
    assert!(asm.contains("__rt_compiled_include"), "runtime includes go through the shared routine");
    // One call per include site: the include code does not grow with the number of sites.
    let calls = asm.matches("__rt_compiled_include").count();
    assert!(calls < 20, "unexpectedly many references to the shared include routine: {calls}");

    // The linked program carries no interpreter either.
    let mut flags = closed_flags(&dir);
    flags.retain(|flag| flag != "--emit-asm");
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    compile_ok(&dir, &flags);
    let binary = fs::read(dir.join("main")).unwrap();
    let hit = |needle: &str| {
        binary.windows(needle.len()).any(|window| window == needle.as_bytes())
    };
    assert!(!hit("elephc_magician"));
    assert!(!hit("__elephc_eval_execute"));
}

/// Compiles `source` as `main.php` in a fresh dir with `@never-link-interpreter --heap-debug`, runs it, and
/// returns `(stdout, heap summary line, dir)`.
fn closed_run(prefix: &str, source: &str) -> (String, String, PathBuf) {
    closed_run_with(prefix, source, &[])
}

/// `closed_run` with extra compiler flags, e.g. `--ini display_errors=stderr` to keep a runtime
/// diagnostic off the stdout that is compared with php's.
fn closed_run_with(prefix: &str, source: &str, extra: &[&str]) -> (String, String, PathBuf) {
    let dir = make_test_dir(prefix);
    fs::write(dir.join("main.php"), source).unwrap();
    let mut flags = vec!["@never-link-interpreter", "--heap-debug"];
    flags.extend_from_slice(extra);
    compile_ok(&dir, &flags);
    let output = run(&dir);
    let heap = text(&output.stderr)
        .lines()
        .filter(|line| line.contains("leak summary") || line.starts_with("Fatal"))
        .collect::<Vec<_>>()
        .join("\n");
    (text(&output.stdout), heap, dir)
}

/// Runs `main.php` of `dir` under php and returns its stdout.
fn php_stdout(dir: &Path) -> String {
    let output = Command::new("php")
        .args(["-d", "display_errors=stderr", "-d", "log_errors=0"])
        .arg(dir.join("main.php"))
        .current_dir(dir)
        .output()
        .expect("php must be installed to pin the reference behaviour");
    text(&output.stdout)
}

const AUTOLOAD_CHAIN: &str = r#"<?php
final class Loader
{
    public array $seen = [];
    public function load(string $class): void
    {
        $this->seen[] = $class;
        echo "Loader::load($class)\n";
    }
}
function secondLoader(string $class): void
{
    echo "secondLoader($class)\n";
}
$loader = new Loader();
var_dump(spl_autoload_register([$loader, 'load']));
var_dump(spl_autoload_register('secondLoader'));
var_dump(spl_autoload_register([$loader, 'load']));
echo count(spl_autoload_functions()), "\n";
$prepended = function (string $class): void {
    echo "prepended($class)\n";
};
spl_autoload_register($prepended, true, true);
echo count(spl_autoload_functions()), "\n";
$name = 'Missing' . ($argc > 5 ? 'A' : 'B');
var_dump(class_exists($name));
var_dump(class_exists($name, false));
var_dump(interface_exists($name));
spl_autoload_call('Direct');
var_dump(spl_autoload_unregister('secondLoader'));
var_dump(spl_autoload_unregister('secondLoader'));
echo count(spl_autoload_functions()), "\n";
var_dump(class_exists('Loader'));
var_dump(class_exists($name));
echo implode(',', $loader->seen), "\n";
"#;

#[test]
fn no_interpreter_autoload_chain_runs_natively_like_php() {
    let (stdout, heap, dir) = closed_run("cw_autoload", AUTOLOAD_CHAIN);
    assert_eq!(stdout, php_stdout(&dir), "autoload chain differs from php");
    assert_eq!(heap, "HEAP DEBUG: leak summary: clean");
    // The interpreter owns no part of it.
    compile_ok(&dir, &["@never-link-interpreter", "--emit-asm"]);
    let asm = fs::read_to_string(dir.join("main.s")).unwrap();
    assert!(!asm.contains("__elephc_eval_register") && !asm.contains("__elephc_eval_execute"));
}

const EXTRACT_AND_CLOSURES: &str = r#"<?php
function f(array $a, mixed $x = null, mixed $y = null)
{
    $x = "orig";
    $n = extract($a);
    return $n . ":" . $x . ":" . ($y ?? "none");
}
function g(array $a, mixed $x = null, mixed $y = null)
{
    $x = "orig";
    $n = extract($a, EXTR_SKIP);
    return $n . ":" . $x . ":" . ($y ?? "none");
}
echo f(['x' => 'new', 'y' => 'why']), "\n";
echo g(['x' => 'new', 'y' => 'why']), "\n";
function wrap(mixed $c, int $v)
{
    $f = Closure::fromCallable($c);
    return $f($v);
}
echo wrap('abs', -4), "\n";
echo wrap(fn(int $q) => $q * 2, 21), "\n";
class K { public function m(int $q) { return $q + 1; } public static function s(int $q) { return $q + 100; } }
echo wrap([new K(), 'm'], 1), "\n";
echo wrap('K::s', 1), "\n";
try {
    wrap('no_such_fn', 1);
} catch (TypeError $e) {
    echo "TypeError\n";
}
"#;

#[test]
fn no_interpreter_extract_and_closure_from_callable_run_natively_like_php() {
    let (stdout, heap, dir) = closed_run("cw_extract", EXTRACT_AND_CLOSURES);
    assert_eq!(stdout, php_stdout(&dir), "extract/fromCallable differ from php");
    assert_eq!(heap, "HEAP DEBUG: leak summary: clean");
}

const EXTRACT_INTO_REFERENCE: &str = r#"<?php
$a = 1; $b = &$a; extract(['a' => 5]); echo $a, $b, "\n";
function f() { $a = 1; $b = &$a; extract(['a' => 7]); echo $a, $b, "\n"; }
f();
"#;

/// `extract()` writes through a local that is bound by reference: both names read the new value.
#[test]
fn no_interpreter_extract_writes_through_a_reference_bound_local() {
    let (stdout, heap, dir) = closed_run("cw_extract_ref", EXTRACT_INTO_REFERENCE);
    assert_eq!(stdout, php_stdout(&dir), "extract into a reference differs from php");
    assert_eq!(heap, "HEAP DEBUG: leak summary: clean");
}

const GET_DEFINED_VARS_AFTER_EXTRACTS: &str = r#"<?php
function f() { extract(['a' => 1]); extract(['b' => 2]); echo json_encode(array_keys(get_defined_vars())), "\n"; }
f();
function h() { extract(['a' => 1]); extract(['a' => 5, 'b' => 2], EXTR_SKIP); echo json_encode(get_defined_vars()), "\n"; }
h();
"#;

/// `get_defined_vars()` lists the keys of every earlier `extract()` of the frame, not only the last.
#[test]
fn no_interpreter_get_defined_vars_lists_every_extract_call() {
    let (stdout, heap, dir) = closed_run("cw_extract_seen", GET_DEFINED_VARS_AFTER_EXTRACTS);
    assert_eq!(stdout, php_stdout(&dir), "get_defined_vars after extract differs from php");
    assert_eq!(heap, "HEAP DEBUG: leak summary: clean");
}

/// `Closure::fromCallable([$context, $name])` with a method name known only at run time -- Carbon's
/// mixins and Laravel's `Component::createVariableFromMethod()` -- is an ARRAY literal, so it took
/// the eval bridge and refused the build without the interpreter. It converts like a gradual value now, keeping the
/// call's scope for a protected method and php's TypeError for a method the class lacks.
const FROM_CALLABLE_RUNTIME_PAIR: &str = r#"<?php
final class Greeter {
    public function hi(string $who): string { return "hi $who"; }
    protected function bye(string $who): string { return "bye $who"; }
    public function own(string $name): Closure { return Closure::fromCallable([$this, $name]); }
}
function make(object $context, string $name): Closure {
    return Closure::fromCallable([$context, $name]);
}
$g = new Greeter();
$names = $argc > 5 ? ['x'] : ['hi', 'bye', 'nope'];
echo $g->own($names[0])('c'), ' ', $g->own($names[1])('c'), ' ', make($g, $names[0])('a'), "\n";
try {
    make($g, $names[2]);
} catch (TypeError $e) {
    echo $e->getMessage(), "\n";
}
"#;

/// A named-argument static call to a class the build without the interpreter lacks is php's `Class "X" not found`
/// like the positional form, not an eval-bridge call. Laravel's `ApplicationBuilder` calls
/// `Folio::route($pages, middleware: ...)` behind `class_exists(Folio::class)` without
/// laravel/folio installed, and the routing closure refused the build without the interpreter.
#[test]
fn no_interpreter_named_argument_call_to_an_absent_class_is_class_not_found() {
    let dir = make_test_dir("cw_absent_named");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . str_replace(\"\\\\\", \"/\", $class) . \".php\";\n    if (is_file($file)) { require $file; }\n});\n$b = new Builder();\necho $b->routes(\"pages\"), \"\\n\";\ntry { echo $b->force(); } catch (Error $e) { echo get_class($e), \": \", $e->getMessage(), \"\\n\"; }\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Builder.php"),
        "<?php\nclass Builder {\n    public function routes(?string $pages): string {\n        if (is_string($pages) && class_exists(\\Laravel\\Folio\\Folio::class)) {\n            \\Laravel\\Folio\\Folio::route($pages, middleware: [\"web\"]);\n            return \"folio\";\n        }\n        return \"none\";\n    }\n    public function force(): string { return \\Laravel\\Folio\\Folio::route(\"x\", middleware: []); }\n}\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
    assert!(text(&output.stderr).contains("HEAP DEBUG: leak summary: clean"));
}

/// A class file whose file-scope code php runs when the class is first loaded is compiled: the code
/// becomes an initializer that the first `new`, static call, static property or constant of the
/// class (or of a subclass) runs, where php's autoload would. psysh's Hoa readline files end with
/// `register_shutdown_function(...)` and `Console::advancedInteraction()`; a build without the interpreter has no
/// autoloader to hand them to, and splicing them would run that code at boot.
#[test]
fn no_interpreter_class_file_scope_code_runs_on_first_use() {
    let dir = make_test_dir("cw_lazy_file_scope");
    fs::create_dir_all(dir.join("src/Hoa")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . str_replace(\"\\\\\", \"/\", $class) . \".php\";\n    if (is_file($file)) { require $file; }\n});\necho \"boot\\n\";\nfunction open(): string { $f = new Hoa\\File(\"a\"); return $f->name(); }\nfunction count_streams(): int { return Hoa\\Stream::$opened; }\nfunction kind(): string { return Hoa\\Stream::KIND . \"/\" . Hoa\\Node::tag(); }\necho \"before\\n\";\necho open(), \" \", count_streams(), \" \", kind(), \"\\n\";\necho open(), \"\\n\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Hoa/Stream.php"),
        "<?php\nnamespace Hoa;\nabstract class Stream {\n    public const KIND = \"stream\";\n    public static int $opened = 0;\n    public function __construct(protected string $n) { self::$opened++; }\n    public static function shutdown(): void { echo \"shutdown \", self::$opened, \"\\n\"; }\n}\nclass Node { public static function tag(): string { return \"node\"; } }\n\\register_shutdown_function([Stream::class, \"shutdown\"]);\n$registry = [\"Library\"];\necho \"Stream.php loaded \", \\count($registry), \"\\n\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Hoa/Node.php"),
        "<?php\nnamespace Hoa;\nrequire_once __DIR__ . \"/Stream.php\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Hoa/File.php"),
        "<?php\nnamespace Hoa;\nfinal class File extends Stream {\n    public function name(): string { return \"file:\" . $this->n; }\n}\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
    assert!(text(&output.stderr).contains("HEAP DEBUG: leak summary: clean"), "{}", text(&output.stderr));
}

/// A class file with file-scope code that the checker then refuses is handed to the runtime
/// autoloader WHOLE: its file-scope code (hoisted in the no-interpreter round, spliced in the
/// interpreter round) is the autoloader's to run, once, and the compiled program no longer names
/// the removed class. psysh's `ProtocolWrapper.php` ends with
/// `stream_wrapper_register('hoa', ProtocolWrapper::class)`, which failed the build as an undefined
/// class once the file was deferred.
#[test]
fn deferred_class_file_takes_its_file_scope_code_along() {
    let dir = make_test_dir("cw_lazy_deferred");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("vendor")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"Hoa\\\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("src/Wrapper.php"),
        "<?php\nnamespace Hoa;\nclass Wrapper {\n    public $context;\n    public function stream_open(string $path, string $mode, int $options, &$opened): bool { return true; }\n    public function stream_eof(): bool { return true; }\n    public function bad(): int { return strlen(1, 2, 3); }\n    public static function hi(): string { return 'hi'; }\n}\n\\stream_wrapper_register('hoa', Wrapper::class);\necho \"registered\\n\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/autoload.php"),
        "<?php\nspl_autoload_register(function (string $class): void { require __DIR__ . '/../src/' . substr($class, 4) . '.php'; });\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/autoload.php';\necho \"boot\\n\";\necho Hoa\\Wrapper::hi(), \"\\n\";\necho Hoa\\Wrapper::hi(), \"\\n\";\n",
    )
    .unwrap();
    let output = compile(&dir, &["--with-eval"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// The php-parser shape of a lazy file: `Lexer.php` requires a file that declares a function behind
/// `if (!function_exists(...))` and then calls it to define its compatibility tokens. The guarded
/// declaration stays a declaration, and the call runs when `Lexer` is first used.
#[test]
fn no_interpreter_required_guarded_function_and_its_call_run_on_first_use() {
    let dir = make_test_dir("cw_lazy_required_compat");
    fs::create_dir_all(dir.join("src/P")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . str_replace(\"\\\\\", \"/\", $class) . \".php\";\n    if (is_file($file)) { require $file; }\n});\nfunction lex(): string { return (new P\\Lexer())->kind(); }\necho defined(\"T_COMPAT_X\") ? \"early\" : \"late\", \"\\n\";\necho lex(), \" \", defined(\"T_COMPAT_X\") ? T_COMPAT_X : -1, \"\\n\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/P/Lexer.php"),
        "<?php\nnamespace P;\nrequire __DIR__ . \"/compat.php\";\nclass Lexer { public function kind(): string { return \"lexer\"; } }\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/P/compat.php"),
        "<?php\nnamespace P;\nif (!\\function_exists(\"P\\\\defineCompat\")) {\n    function defineCompat(): void { if (!\\defined(\"T_COMPAT_X\")) { \\define(\"T_COMPAT_X\", 4242); } }\n}\ndefineCompat();\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
    assert!(text(&output.stderr).contains("HEAP DEBUG: leak summary: clean"), "{}", text(&output.stderr));
}

/// A class file php itself refuses to load (an override incompatible with its parent's method)
/// and the files whose classes extend it never run in php, so they are notes, not a refused
/// build. psysh's Hoa `FileLink::create(string $name, string $target)` overrides
/// `File::create(string $name)`, and `FileLinkRead` / `FileLinkReadWrite` extend it.
#[test]
fn no_interpreter_class_file_php_refuses_to_load_is_a_note() {
    let dir = make_test_dir("cw_php_load_fatal");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . $class . \".php\";\n    if (is_file($file)) { require $file; }\n});\nfunction never(): string { return Worse::create('a', 'b') ? 'y' : 'n'; }\necho (new Base())->name(), \"\\n\";\nif ($argc > 5) { echo never(), \"\\n\"; }\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Base.php"),
        "<?php\nclass Base {\n    public static function create(string $name): bool { return true; }\n    public function name(): string { return 'base'; }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Bad.php"),
        "<?php\nclass Bad extends Base {\n    public static function create(string $name, string $target): bool { return false; }\n}\n",
    )
    .unwrap();
    fs::write(dir.join("src/Worse.php"), "<?php\nclass Worse extends Bad {}\n").unwrap();
    let output = compile(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("php refuses to load it"), "{stderr}");
    let run = run(&dir);
    assert_eq!(text(&run.stdout), php_stdout(&dir));
    assert!(text(&run.stderr).contains("HEAP DEBUG: leak summary: clean"), "{}", text(&run.stderr));
}

/// Dumped cache files reached through computed paths run from the include table: a translation
/// catalogue that builds its result in locals, and a cache value holding anonymous classes. Both
/// were missing from it, so a binary with no interpreter answered `Failed to open stream`.
#[test]
fn no_interpreter_includes_dumped_cache_files_through_computed_paths() {
    let dir = make_test_dir("cw_dumped_cache");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("var")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("src/Catalogue.php"),
        "<?php\nnamespace App;\nfinal class Catalogue {\n    private ?Catalogue $fallback = null;\n    public function __construct(public string $locale, private array $messages) {}\n    public function add(Catalogue $c): void { $this->fallback = $c; }\n    public function get(string $k): string { return $this->messages[$k] ?? $this->fallback?->get($k) ?? $k; }\n}\n",
    )
    .unwrap();
    fs::write(dir.join("src/Value.php"), "<?php\nnamespace App;\ninterface Value { public function value(): mixed; }\n").unwrap();
    fs::write(
        dir.join("var/catalogue.fr.php"),
        "<?php\n\nuse App\\Catalogue;\n\n$catalogue = new Catalogue('fr', array (\n  'a' => 'A-fr',\n));\n$catalogueEn = new Catalogue('en', array (\n  'b' => 'B-en',\n));\n$catalogue->add($catalogueEn);\n\nreturn $catalogue;\n",
    )
    .unwrap();
    fs::write(
        dir.join("var/metadata.php"),
        "<?php\n\n// This file has been auto-generated.\n\nreturn [['k' => 0], [0 => new class() implements \\App\\Value { public function value(): mixed { return ['deep' => 42]; } }]];\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nforeach (['fr'] as $locale) {\n    $c = include __DIR__ . '/var/catalogue.' . $locale . '.php';\n    echo $c->locale, ' ', $c->get('a'), ' ', $c->get('b'), ' ', $c->get('c'), \"\\n\";\n}\n$name = 'metadata';\n[$keys, $values] = include __DIR__ . \"/var/$name.php\";\necho json_encode($keys), ' ', json_encode($values[0]->value()), \"\\n\";\n",
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter", "--heap-debug"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    let run = run(&dir);
    assert_eq!(text(&run.stdout), "fr A-fr B-en c\n{\"k\":0} {\"deep\":42}\n");
    assert!(text(&run.stderr).contains("HEAP DEBUG: leak summary: clean"), "{}", text(&run.stderr));
}

/// A method or function reflected from a run-time value knows where it was declared: the Symfony
/// Demo reads its controller's source through `getFileName()` on every page, and its row carried
/// no location, so the file was `""`.
#[test]
fn no_interpreter_reflected_members_know_their_file_and_lines() {
    let dir = make_test_dir("cw_member_location");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("src/Ctl.php"),
        "<?php\nnamespace App;\n\nabstract class Base {\n    public function inherited(int $a): int {\n        return $a;\n    }\n}\n\nfinal class Ctl extends Base {\n    public function index(string $x = 'd'): string\n    {\n        return $x;\n    }\n    public static function st(): int { return 1; }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nuse App\\Ctl;\nfunction plain(int $x) {\n    return $x;\n}\n$cases = [\n    new ReflectionMethod(new Ctl(), 'index'),\n    new ReflectionMethod(Ctl::class, 'st'),\n    new ReflectionMethod(new Ctl(), 'inherited'),\n    new ReflectionFunction('plain'),\n];\nforeach ($cases as $r) {\n    echo $r->getName(), ' ', basename($r->getFileName()), ' ', $r->getStartLine(), ' ', $r->getEndLine(), \"\\n\";\n}\n$m = new ReflectionMethod(new Ctl(), 'index');\necho trim(file($m->getFileName())[$m->getStartLine() - 1]), \"\\n\";\n",
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(
        text(&run(&dir).stdout),
        "index Ctl.php 11 14\nst Ctl.php 15 15\ninherited Ctl.php 5 7\nplain main.php 3 5\n\
         public function index(string $x = 'd'): string\n"
    );
}

/// The project's data files are parsed after the entry's includes and join the same compile. They
/// went through the resolver that starts a compile, which numbered files from 1 again, so a data
/// file took the identity of a class file: `getFileName()` answered `sg.php` for a Symfony Demo
/// controller, and every exception named a language table.
#[test]
fn no_interpreter_data_files_keep_the_identity_of_included_class_files() {
    let dir = make_test_dir("cw_source_identity");
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::write(dir.join("aaa_data.php"), "<?php\nreturn ['a' => 1];\n").unwrap();
    fs::write(
        dir.join("lib.php"),
        "<?php\nclass Lib {\n    public function go() {\n        throw new Exception('x');\n    }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/lib.php';\necho basename((new ReflectionMethod('Lib', 'go'))->getFileName()), \"\\n\";\ntry { (new Lib())->go(); } catch (Exception $e) { echo basename($e->getFile()), ':', $e->getLine(), \"\\n\"; }\n",
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), "lib.php\nlib.php:4\n");
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// `include` goes by a file's content, not its name: a dumped `.map` is a data file like any other.
#[test]
fn no_interpreter_includes_a_php_data_file_of_any_extension() {
    let dir = make_test_dir("cw_map_extension");
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\\\":"src/"}}}"#).unwrap();
    fs::write(dir.join("templates.map"), "<?php\n\nreturn ['a' => 'first'];\n").unwrap();
    fs::write(dir.join("notes.map"), "not php at all\n").unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\n$file = __DIR__ . '/templates' . '.map';\n$map = include $file;\necho $map['a'], \"\\n\";\n",
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), "first\n");
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// A class file whose parent no file declares stays out of the program, but loading it still does
/// what php does: it asks the autoloaders for the parent, then fails. Symfony's
/// `ClassExistenceResource` turns that into the `ReflectionException` its `FileLoader` skips, so a
/// fixture over a dev-only bundle does not stop `debug:autowiring`.
#[test]
fn no_interpreter_loading_a_class_with_a_missing_parent_fails_like_php() {
    let dir = make_test_dir("cw_missing_parent");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\\\":"src/"}}}"#).unwrap();
    fs::write(dir.join("src/Fix.php"), "<?php\nnamespace App;\nuse Vendor\\Missing\\Base;\nclass Fix extends Base {}\n").unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
class Loader {
    public function load(string $c): void {
        $f = __DIR__ . '/src/' . substr($c, 4) . '.php';
        if (str_starts_with($c, 'App\\') && is_file($f)) { require $f; }
    }
}
spl_autoload_register([new Loader(), 'load']);
try { var_dump(class_exists('App\Fix')); } catch (Throwable $t) { echo get_class($t), ': ', $t->getMessage(), "\n"; }
spl_autoload_register(function (string $c) { echo "asked $c\n"; throw new ReflectionException("no $c"); });
try { var_dump(class_exists('App\Fix')); } catch (Throwable $t) { echo get_class($t), ': ', $t->getMessage(), "\n"; }
"#,
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// A config file returning a closure is reached by a computed path, as a framework's loader does
/// with ux-live-component's `config/routes.php`, and the closure needs no `static` to be a unit.
#[test]
fn no_interpreter_answers_a_computed_include_of_a_file_returning_a_closure() {
    let dir = make_test_dir("cw_config_closure");
    fs::create_dir_all(dir.join("config")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("config/routes.php"),
        "<?php\nreturn function (array $routes) {\n    $routes[] = 'live';\n    return $routes;\n};\n",
    )
    .unwrap();
    // doctrine-bundle's config files open with this directive.
    fs::write(
        dir.join("config/dbal.php"),
        "<?php\n\ndeclare(strict_types=1);\n\nnamespace App\\Config;\n\nreturn static function (array $routes) {\n    $routes[] = 'dbal';\n    return $routes;\n};\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
class Loader {
    public function load(string $path): mixed { return include $path; }
}
foreach (['routes', 'dbal'] as $name) {
    $configure = (new Loader)->load(__DIR__ . '/config/' . $name . '.php');
    echo get_debug_type($configure), ' ', implode(',', $configure(['home'])), "\n";
}
"#,
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// Every refused condition of a `match` is compiled to php's fault in one round: each round is a
/// full check of the program, and `SymfonyCaster` spent four of them on four arms of one `match`.
///
/// The default build types each demotable fault in the round that meets it
/// (`CheckOptions::tolerate_runtime_faults`), so the whole program is checked once.
#[test]
fn no_interpreter_demotes_every_match_condition_in_one_round() {
    let log = compile_match_rounds_fixture("cw_match_rounds", None);
    let checks = log.matches("[elephc-typecheck] round").count();
    assert_eq!(checks, 1, "the round that meets the faults also types their demotion");
}

/// The same `match` with fault tolerance off (`ELEPHC_TOLERATE_RUNTIME_FAULTS=0`): the first check
/// refuses, and it must refuse every arm at once, so a single re-check passes.
#[test]
fn no_interpreter_demotes_every_match_condition_in_one_refusing_round() {
    let log = compile_match_rounds_fixture("cw_match_rounds_untolerated", Some("0"));
    let checks = log.matches("[elephc-typecheck] round").count();
    // The undefined constants are no longer refusals, so even without fault tolerance the first
    // check passes and no re-check is needed.
    assert_eq!(checks, 1, "nothing refuses, so one check passes");
}

/// Compiles the three-undefined-constant `match` project, asserts each arm is compiled to php's
/// `Error` and the binary prints what php prints, and returns the compiler's log.
fn compile_match_rounds_fixture(prefix: &str, tolerate_runtime_faults: Option<&str>) -> String {
    let dir = make_test_dir(prefix);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("src/Caster.php"),
        "<?php\nnamespace App;\nclass State { public const KNOWN = 0; }\nclass Caster {\n    public static function name(int $s): string {\n        return match ($s) {\n            State::KNOWN => 'known',\n            State::ONE => 'one',\n            State::TWO => 'two',\n            State::THREE => 'three',\n            default => 'other',\n        };\n    }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
spl_autoload_register(function (string $c): void {
    $f = __DIR__ . '/src/' . substr($c, 4) . '.php';
    if (str_starts_with($c, 'App\\') && is_file($f)) { require $f; }
});
echo App\Caster::name(0), "\n";
try { echo App\Caster::name(5), "\n"; } catch (Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
"#,
    )
    .unwrap();
    let mut command = Command::new(elephc_bin());
    command.arg("build");
    command
        .env("XDG_CACHE_HOME", dir.join("cache-root"))
        .env("ELEPHC_TYPECHECK_TIMES", "1")
        .env("ELEPHC_NEVER_LINK_INTERPRETER", "1")
        .current_dir(&dir)
        .args(["--php-version", "8.5"])
        .arg(dir.join("main.php"));
    if let Some(value) = tolerate_runtime_faults {
        command.env("ELEPHC_TOLERATE_RUNTIME_FAULTS", value);
    }
    let output = command.output().expect("failed to spawn elephc");
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    let log = format!("{}{}", text(&output.stdout), text(&output.stderr));
    // An undefined class constant is a run-time lookup, not a demoted fault: no note names it.
    assert!(!log.contains("Undefined constant App\\State::"), "constants need no demotion note:\n{log}");
    // php -n 8.5.10 on the same files prints exactly this.
    assert_eq!(text(&run(&dir).stdout), "known\nError: Undefined constant App\\State::ONE\n");
    log
}

/// A rebuild starts from the refusals the first build remembered. A class php cannot load, and
/// what extends it at any depth, must then come out the same as on the first build: the memo used
/// to hand them to a run-time autoloader that a build without the interpreter does not have, and every rebuild of
/// the Symfony Demo failed.
#[test]
fn no_interpreter_rebuild_keeps_what_php_cannot_load() {
    let dir = make_test_dir("cw_rebuild_memo");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("src/Base.php"),
        "<?php\nnamespace App;\nuse Vendor\\Missing\\Parent1;\nabstract class Base extends Parent1 {}\n",
    )
    .unwrap();
    fs::write(dir.join("src/Middle.php"), "<?php\nnamespace App;\nabstract class Middle extends Base {}\n").unwrap();
    fs::write(dir.join("src/Leaf.php"), "<?php\nnamespace App;\nclass Leaf extends Middle {}\n").unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
spl_autoload_register(function (string $c): void {
    $f = __DIR__ . '/src/' . substr($c, 4) . '.php';
    if (str_starts_with($c, 'App\\') && is_file($f)) { require $f; }
});
foreach (['App\Leaf', 'App\Middle'] as $name) {
    try { var_dump(class_exists($name)); } catch (Throwable $t) { echo get_class($t), ': ', $t->getMessage(), "\n"; }
}
"#,
    )
    .unwrap();
    let expected = php_stdout(&dir);
    for round in 0..2 {
        let output = compile(&dir, &["@never-link-interpreter"]);
        assert!(output.status.success(), "build {round}: {}{}", text(&output.stdout), text(&output.stderr));
        assert_eq!(text(&run(&dir).stdout), expected, "build {round}");
    }
}

/// A dependency class reached only through a name concatenated at run time is compiled: each
/// branch the concatenation can spell is a candidate. Scripts of a package are not classes, and a
/// package installed for development stays out.
#[test]
fn no_interpreter_compiles_a_dependency_class_a_concatenated_name_reaches() {
    let dir = make_test_dir("cw_vendor_roots");
    fs::create_dir_all(dir.join("vendor/acme/lib/src/bin")).unwrap();
    fs::create_dir_all(dir.join("vendor/acme/devtool/src")).unwrap();
    fs::create_dir_all(dir.join("vendor/composer")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("vendor/composer/installed.json"),
        r#"{"packages":[
{"name":"acme/lib","autoload":{"psr-4":{"Acme\\Lib\\":"src/"}},"install-path":"../acme/lib"},
{"name":"acme/devtool","autoload":{"psr-4":{"Acme\\Dev\\":"src/"}},"install-path":"../acme/devtool"}
],"dev-package-names":["acme/devtool"]}"#,
    )
    .unwrap();
    fs::write(
        dir.join("vendor/acme/lib/composer.json"),
        r#"{"name":"acme/lib","autoload":{"psr-4":{"Acme\\Lib\\":"src/"}}}"#,
    )
    .unwrap();
    fs::write(
        dir.join("vendor/acme/devtool/composer.json"),
        r#"{"name":"acme/devtool","autoload":{"psr-4":{"Acme\\Dev\\":"src/"}}}"#,
    )
    .unwrap();
    fs::write(
        dir.join("vendor/acme/lib/src/Listed.php"),
        "<?php\nnamespace Acme\\Lib;\nclass Listed { public function hi(): string { return 'listed'; } }\n",
    )
    .unwrap();
    // A script whose require fails: compiling it as a class would stop the build.
    fs::write(
        dir.join("vendor/acme/lib/src/bin/tool.php"),
        "<?php\nrequire __DIR__ . '/no-such-file.php';\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/acme/devtool/src/Dev.php"),
        "<?php\nnamespace Acme\\Dev;\nclass Dev { public function hi(): int { return strlen(1, 2, 3); } }\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
spl_autoload_register(function (string $class): void {
    $file = __DIR__ . '/vendor/acme/lib/src/' . substr($class, strlen('Acme\Lib\\')) . '.php';
    if (is_file($file)) { require $file; }
});
$name = 'Acme\Lib\\' . ($argc > 5 ? 'Other' : 'Listed');
echo (new $name)->hi(), "\n";
"#,
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), "listed\n");
}

/// A container registration globs a dependency's directory, as symfony's validator constraints are
/// registered (`$loader->load('Ns\\', $dir.'/*Validator.php')`): every class the glob matches is
/// compiled, though only the listing at run time names it. A class of the same dependency that
/// nothing reaches stays out of the binary: the project's classes and the globbed ones are the
/// roots, not every class of every dependency.
#[test]
fn no_interpreter_compiles_the_dependency_classes_a_registration_globs() {
    let dir = make_test_dir("cw_glob_roots");
    fs::create_dir_all(dir.join("vendor/acme/lib/src/Rules")).unwrap();
    fs::create_dir_all(dir.join("vendor/composer")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("vendor/composer/installed.json"),
        r#"{"packages":[{"name":"acme/lib","autoload":{"psr-4":{"Acme\\Lib\\":"src/"}},"install-path":"../acme/lib"}]}"#,
    )
    .unwrap();
    fs::write(
        dir.join("vendor/acme/lib/composer.json"),
        r#"{"name":"acme/lib","autoload":{"psr-4":{"Acme\\Lib\\":"src/"}}}"#,
    )
    .unwrap();
    for (class, word) in [("LengthRule", "length"), ("RangeRule", "range")] {
        fs::write(
            dir.join(format!("vendor/acme/lib/src/Rules/{class}.php")),
            format!("<?php\nnamespace Acme\\Lib\\Rules;\nclass {class} {{ public function hi(): string {{ return '{word}'; }} }}\n"),
        )
        .unwrap();
    }
    fs::write(
        dir.join("vendor/acme/lib/src/Rules/Helper.php"),
        "<?php\nnamespace Acme\\Lib\\Rules;\nclass Helper { public function hi(): string { return 'never-reached-marker'; } }\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
spl_autoload_register(function (string $class): void {
    $file = __DIR__ . '/vendor/acme/lib/src/' . str_replace('\\', '/', substr($class, strlen('Acme\Lib\\'))) . '.php';
    if (is_file($file)) { require $file; }
});
final class Loader
{
    public function load(string $prefix, string $resource): void
    {
        $found = [];
        foreach (glob($resource) as $file) { $found[] = $prefix . basename($file, '.php'); }
        sort($found);
        foreach ($found as $class) { echo (new $class)->hi(), "\n"; }
    }
}
(new Loader())->load('Acme\\Lib\\Rules\\', __DIR__ . '/vendor/acme/lib/src/Rules/*Rule.php');
"#,
    )
    .unwrap();
    assert_eq!(php_stdout(&dir), "length\nrange\n");
    compile_ok(&dir, &[]);
    assert_eq!(text(&run(&dir).stdout), "length\nrange\n");
    let binary = fs::read(dir.join("main")).unwrap();
    let marker = b"never-reached-marker";
    assert!(
        !binary.windows(marker.len()).any(|window| window == marker),
        "a dependency class nothing reaches is not compiled"
    );
}

/// php autoloads nothing for a class named only in a parameter type, an `instanceof` or a
/// `catch`: such a class is not compiled, and `class_exists($name, false)` stays false for it as in
/// php. An interface a used class implements is still loaded through that class.
#[test]
fn no_interpreter_does_not_load_a_class_only_types_name() {
    let dir = make_test_dir("cw_lazy_types");
    // A Composer dependency: its classes are compiled only when something reaches them.
    fs::create_dir_all(dir.join("vendor/acme/lib/src")).unwrap();
    fs::create_dir_all(dir.join("vendor/composer")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("vendor/composer/installed.json"),
        r#"{"packages":[{"name":"acme/lib","autoload":{"psr-4":{"Acme\\":"src/"}},"install-path":"../acme/lib"}]}"#,
    )
    .unwrap();
    fs::write(dir.join("vendor/acme/lib/composer.json"), r#"{"name":"acme/lib","autoload":{"psr-4":{"Acme\\":"src/"}}}"#).unwrap();
    let class = |name: &str, body: &str| {
        fs::write(dir.join(format!("vendor/acme/lib/src/{name}.php")), format!("<?php\nnamespace Acme;\n{body}\n")).unwrap();
    };
    class("Shape", "interface Shape { public function name(): string; }");
    class("Used", "class Used implements Shape { public function name(): string { return 'used'; } }");
    class("OnlyTyped", "class OnlyTyped { public function marker(): string { return 'only-typed-marker'; } }");
    class("NeverThrown", "class NeverThrown extends \\Exception { public function marker(): string { return 'never-thrown-marker'; } }");
    fs::write(
        dir.join("vendor/autoload.php"),
        "<?php\nspl_autoload_register(function (string $c): void { $f = __DIR__ . '/acme/lib/src/' . substr($c, 5) . '.php'; if (is_file($f)) { require $f; } });\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
require __DIR__ . '/vendor/autoload.php';
use Acme\{Shape, OnlyTyped, Used, NeverThrown};
function show(Shape $s, ?OnlyTyped $o = null): string { return $s->name() . ($o instanceof OnlyTyped ? '!' : ''); }
try { echo show(new Used()), "\n"; } catch (NeverThrown $e) { echo $e->marker(); }
var_dump(class_exists('Acme\OnlyTyped', false));
var_dump(new Used() instanceof OnlyTyped);
var_dump(new Used() instanceof Shape);
"#,
    )
    .unwrap();
    let expected = php_stdout(&dir);
    assert_eq!(expected, "used\nbool(false)\nbool(false)\nbool(true)\n");
    compile_ok(&dir, &[]);
    assert_eq!(text(&run(&dir).stdout), expected);
    let binary = fs::read(dir.join("main")).unwrap();
    for marker in [&b"only-typed-marker"[..], b"never-thrown-marker"] {
        assert!(
            !binary.windows(marker.len()).any(|window| window == marker),
            "{} is compiled though only types name its class",
            String::from_utf8_lossy(marker)
        );
    }
}

/// A bridge to an optional dependency is compiled too. Its class over the missing package cannot
/// load, so what uses that class only has to compile: `AmpResponse` writes `AmpClientState`
/// properties, and flex's `Downloader` indexes what a Composer method returns.
#[test]
fn no_interpreter_compiles_code_over_a_class_that_cannot_load() {
    let dir = make_test_dir("cw_absent_bridge");
    fs::write(
        dir.join("main.php"),
        r#"<?php
class Gone { public function load(): void {} }
function write(AbsentState $multi, int $id) {
    $multi->lastTimeout = null;
    $multi->openHandles[$id] = 1;
    ++$multi->responseCount;
    unset($multi->pushed['site'][$id]);
}
function read(Gone $repo) {
    $result = $repo->load();
    return $result['packages'] ?? [];
}
echo function_exists('write') ? "compiled\n" : "missing\n";
if ($argc > 5) { write(new stdClass, 1); read(new Gone); }
"#,
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), "compiled\n");
}

/// A builtin without a run-time wrapper stays reachable by the name a string holds: twig registers
/// `'json_encode'` as a filter and `ReflectionCallable` turns the name into a closure.
#[test]
fn no_interpreter_calls_a_builtin_a_string_names() {
    let dir = make_test_dir("cw_builtin_by_name");
    fs::write(
        dir.join("main.php"),
        r#"<?php
function close(mixed $name) { return \Closure::fromCallable($name); }
foreach (['json_encode', 'max', 'min', 'range', 'implode', 'round', 'strip_tags', 'number_format'] as $name) {
    echo (new ReflectionFunction(close($name)))->getNumberOfParameters(), ' ';
}
echo "\n", close('json_encode')(['a' => 1]), ' ', close('max')(1, 5, 3), ' ', close('max')([2, 9]), ' ';
echo close('min')(4, 2), ' ', implode(',', close('range')(1, 3)), ' ', close('implode')('-', [1, 2]), ' ';
echo close('round')(1.26, 1), ' ', close('strip_tags')('<b>x</b>'), ' ', close('number_format')(1234.5, 1), "\n";
$name = 'json_encode';
echo $name([1]), ' ', implode(',', array_map('round', [1.4, 2.6])), ' ', call_user_func('max', 3, 8), "\n";
"#,
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// A literal that only names an array element or asks whether a function exists is never a value
/// a call receives, so it declares no wrapper: the throwable trace prelude's `$frame['file']`
/// gave every program that throws a `file()` wrapper and the seven stream helpers it calls, 8% of
/// a small program's assembly. A builtin name held as a value keeps its wrapper.
#[test]
fn no_interpreter_declares_no_wrapper_for_a_literal_only_used_as_a_key() {
    let dir = make_test_dir("cw_builtin_key_literal");
    fs::write(
        dir.join("main.php"),
        r#"<?php
$frame = [];
$frame['file'] = 'a.php';
$frame['strip_tags'] = 'b';
echo $frame['file'], isset($frame['json_encode']) ? 'y' : 'n';
echo array_key_exists('number_format', $frame) ? 'y' : 'n', function_exists('implode') ? 'y' : 'n';
$name = 'round';
echo ' ', $name(1.6), "\n";
"#,
    )
    .unwrap();
    let output = compile(&dir, &["--emit-asm"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    let asm = fs::read_to_string(dir.join("main.s")).unwrap();
    for key in ["file", "strip_tags", "json_encode", "number_format", "implode"] {
        assert!(
            !asm.contains(&format!("@fn name=__elephc_callable_{key} ")),
            "a wrapper was declared for the key '{key}'"
        );
    }
    assert!(asm.contains("@fn name=__elephc_callable_round "), "the called name lost its wrapper");
    assert!(!asm.contains("@fn name=__elephc_file_context "), "the stream helpers came back");
    let output = compile(&dir, &[]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// A literal naming what a wrapper cannot call declares none, and the program runs as php's:
/// an extension builtin `--strict-php` hides (`clamp`), the user function that shadows one, and a
/// dedicated syntax (`buffer_new`), which is no function a name can call.
#[test]
fn no_interpreter_declares_no_wrapper_a_name_cannot_call() {
    let cases: [(&str, &[&str], &str); 3] = [
        (
            "hidden",
            &["--strict-php", "--php-version", "8.5"],
            "<?php\n$n = $argc > 5 ? 'clamp' : 'strlen';\necho $n('abc'), \"\\n\";\n",
        ),
        (
            "shadowed",
            &["--strict-php", "--php-version", "8.5"],
            "<?php\nfunction clamp(int $v, int $lo, int $hi): int { return max($lo, min($hi, $v)); }\n$n = $argc > 5 ? 'strlen' : 'clamp';\necho $n(15, 1, 9), \"\\n\";\n",
        ),
        (
            "syntax",
            &[],
            "<?php\n$m = $argc > 5 ? 'buffer_new' : 'strtoupper';\necho $m('x'), \"\\n\";\n",
        ),
    ];
    for (label, flags, source) in cases {
        let dir = make_test_dir(&format!("cw_no_wrapper_{label}"));
        fs::write(dir.join("main.php"), source).unwrap();
        let output = compile(&dir, flags);
        assert!(output.status.success(), "{label}: {}{}", text(&output.stdout), text(&output.stderr));
        assert_eq!(text(&run(&dir).stdout), php_stdout(&dir), "{label}");
    }
}

/// php evaluates a class constant when it is read, so a class naming a constant of an extension
/// that is not installed still loads: symfony's `RedisCaster` and `\Redis::FAILOVER_NONE`.
#[test]
fn no_interpreter_reflects_a_class_whose_constant_names_an_absent_extension() {
    let dir = make_test_dir("cw_absent_constant");
    fs::write(
        dir.join("main.php"),
        r#"<?php
class Caster { public const OK = 1; public const MODES = [\AbsentExt::NONE => 'none']; }
$class = new ReflectionClass(class_exists($argv[1] ?? 'Caster') ? ($argv[1] ?? 'Caster') : 'stdClass');
echo $class->getName(), ' ', Caster::OK, ' ', var_export($class->hasConstant('OK'), true), "\n";
"#,
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// PHPUnit-based helpers ship with production packages (`Symfony\Component\Form\Test\TypeTestCase`)
/// while phpunit stays uninstalled. A build without the interpreter compiles them, and php fails to load them: the
/// compiler's `PHPUnit\Framework\TestCase` alias, whose API is partial, must not stand in for it.
#[test]
fn no_interpreter_declares_no_phpunit_alias() {
    let dir = make_test_dir("cw_phpunit_alias");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("src/Helper.php"),
        "<?php\nnamespace App;\nuse PHPUnit\\Framework\\TestCase;\nabstract class Helper extends TestCase {\n    public function mock(): object { return $this->createMock(\\stdClass::class); }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
spl_autoload_register(function (string $c): void {
    $f = __DIR__ . '/src/' . substr($c, 4) . '.php';
    if (str_starts_with($c, 'App\\') && is_file($f)) { require $f; }
});
var_dump(class_exists('PHPUnit\Framework\TestCase'));
try { var_dump(class_exists('App\Helper')); } catch (Throwable $t) { echo get_class($t), ': ', $t->getMessage(), "\n"; }
"#,
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// A function no code calls can still be reached by the name a string holds: a build without the interpreter keeps
/// it for `ReflectionFunction`, `function_exists()` and a call through the name.
#[test]
fn no_interpreter_keeps_a_function_only_a_string_names() {
    let source = r#"<?php
namespace App { function by_name(int $v): int { return $v + 1; } }
namespace {
function pick() { return ['n' => 'App\by_name']; }
$name = pick()['n'];
$r = new ReflectionFunction($name);
echo $r->getName(), ' ', $r->getNumberOfParameters(), "\n";
var_dump(function_exists($name));
}
"#;
    let (stdout, _, dir) = closed_run("cw_function_by_string", source);
    assert_eq!(stdout, php_stdout(&dir));
}

/// The project's `autoload` classes are compiled whether or not code names them, the ones of
/// `autoload-dev` are not: a test class's `bootstrap.php` requires `vendor/autoload.php`.
#[test]
fn no_interpreter_roots_the_project_autoload_but_not_its_dev_autoload() {
    let dir = make_test_dir("cw_project_roots");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("composer.json"),
        r#"{"autoload":{"psr-4":{"App\\\\":"src/"}},"autoload-dev":{"psr-4":{"App\\\\Tests\\\\":"tests/"}}}"#,
    )
    .unwrap();
    fs::write(dir.join("src/Listed.php"), "<?php\nnamespace App;\nclass Listed { public function hi() { return 'listed'; } }\n").unwrap();
    fs::write(dir.join("lib.php"), "<?php\nclass Lib {}\n").unwrap();
    fs::write(dir.join("tests/Boot.php"), "<?php\nnamespace App\\Tests;\nrequire __DIR__ . '/../lib.php';\nclass Boot {}\n").unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
require __DIR__ . '/lib.php';
$class = 'App\\' . 'Listed';
var_dump(class_exists($class, false));
echo (new ReflectionClass($class))->getShortName(), "\n";
"#,
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert!(text(&run(&dir).stdout).ends_with("Listed\n"), "{}", text(&run(&dir).stdout));
}

/// `class_exists()` runs the loaders whatever spelling names the class: a property read was asked
/// natively only, so `ClassExistenceResource` never learned that a fixture over a dev-only bundle
/// cannot load. A name held in an element and one that takes the variant path too.
#[test]
fn no_interpreter_probe_of_a_property_runs_the_autoloaders() {
    let (stdout, _, dir) = closed_run(
        "cw_probe_property",
        r#"<?php
class Holder { public string $name = 'Far\\Away'; public array $names = ['k' => 'Far\\Other'];
    public function probe() { return class_exists($this->name); }
    public function element() { return class_exists($this->names['k']); } }
spl_autoload_register(function (string $c) { echo "asked $c\n"; });
$h = new Holder();
var_dump($h->probe(), $h->element());
"#,
    );
    assert!(stdout.contains("asked Far\\Away"), "{stdout}");
    assert_eq!(stdout, php_stdout(&dir));
}

/// A function of an included file is compiled under a generated symbol and answers to its public
/// name: `debug:twig` reflects `twig_get_form_parent()` from a string.
#[test]
fn no_interpreter_reflects_a_function_of_an_included_file_by_name() {
    let dir = make_test_dir("cw_variant_reflection");
    fs::write(dir.join("lib.php"), "<?php\nnamespace App;\nfunction by_name(int $v): int { return $v + 1; }\n").unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
require __DIR__ . '/lib.php';
$name = 'App\\' . 'by_' . 'name';
$r = new ReflectionFunction($name);
echo $r->getName(), ' ', $r->getNumberOfParameters(), "\n";
echo $name(2), "\n";
"#,
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    assert!(output.status.success(), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// A backend re-run is a new process: a file the first round classified as harmless (here, one
/// php refuses to load) stays harmless, while one it inherits with no such verdict still refuses
/// the build. `KernelBrowser` was a note in the first round of the Symfony Demo build and a
/// reason to refuse it in the second.
#[test]
fn no_interpreter_rerun_keeps_the_harmless_verdict_of_a_deferred_file() {
    let dir = make_test_dir("cw_rerun_harmless");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . $class . \".php\";\n    if (is_file($file)) { require $file; }\n});\nfunction never(): string { return (new Browser())->name(); }\necho \"ok\\n\";\nif ($argc > 5) { echo never(), \"\\n\"; }\n",
    )
    .unwrap();
    fs::write(dir.join("src/Browser.php"), "<?php\nclass Browser {}\n").unwrap();
    let file = dir.join("src/Browser.php").canonicalize().unwrap();
    let rerun = |harmless: bool| {
        let mut cmd = Command::new(elephc_bin());
        cmd.arg("build");
        cmd.env("XDG_CACHE_HOME", dir.join("cache-root"));
        cmd.env("ELEPHC_DEFERRED_CLASS_FILES", &file);
        if harmless {
            cmd.env("ELEPHC_HARMLESS_DEFERRED_CLASS_FILES", &file);
        }
        cmd.env("ELEPHC_NEVER_LINK_INTERPRETER", "1");
        cmd.current_dir(&dir).arg("--php-version").arg("8.5").arg(dir.join("main.php"));
        cmd.output().expect("failed to spawn elephc")
    };
    let refused = rerun(false);
    let refused_text = format!("{}{}", text(&refused.stdout), text(&refused.stderr));
    assert!(!refused.status.success(), "{refused_text}");
    assert!(refused_text.contains("handed to the runtime autoloader"), "{refused_text}");
    let kept = rerun(true);
    assert!(kept.status.success(), "{}{}", text(&kept.stdout), text(&kept.stderr));
}

/// A class file whose parent no file declares (symfony/framework-bundle's `KernelBrowser` over
/// the dev-only browser-kit) is one php refuses to load (`Class "…" not found`), so it and its
/// subclasses are notes, not a refused build without the interpreter.
#[test]
fn no_interpreter_class_file_with_a_missing_parent_is_a_note() {
    let dir = make_test_dir("cw_missing_parent");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . $class . \".php\";\n    if (is_file($file)) { require $file; }\n});\nfunction never(): string { return (new Browser2())->name(); }\necho (new Base())->name(), \"\\n\";\nif ($argc > 5) { echo never(), \"\\n\"; }\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Base.php"),
        "<?php\nclass Base {\n    public function name(): string { return 'base'; }\n}\n",
    )
    .unwrap();
    fs::write(dir.join("src/Browser.php"), "<?php\nclass Browser extends AbstractBrowserFromDevPackage {}\n").unwrap();
    fs::write(dir.join("src/Browser2.php"), "<?php\nclass Browser2 extends Browser {}\n").unwrap();
    let output = compile(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("php refuses to load it"), "{stderr}");
    let run = run(&dir);
    assert_eq!(text(&run.stdout), php_stdout(&dir));
    assert!(text(&run.stderr).contains("HEAP DEBUG: leak summary: clean"), "{}", text(&run.stderr));
}

#[test]
fn no_interpreter_closure_from_callable_of_a_runtime_method_pair() {
    let (stdout, heap, dir) = closed_run("cw_fromcallable_pair", FROM_CALLABLE_RUNTIME_PAIR);
    assert_eq!(stdout, php_stdout(&dir), "fromCallable pair differs from php");
    assert_eq!(heap, "HEAP DEBUG: leak summary: clean");
}

#[test]
fn no_interpreter_indexes_composers_generated_runtime_classes() {
    let dir = make_test_dir("cw_composer");
    fs::write(
        dir.join("composer.json"),
        r#"{"autoload": {"psr-4": {"App\\": "src/"}}}"#,
    )
    .unwrap();
    fs::create_dir_all(dir.join("vendor/composer")).unwrap();
    fs::write(
        dir.join("vendor/composer/autoload_classmap.php"),
        "<?php\n\n$vendorDir = dirname(__DIR__);\n$baseDir = dirname($vendorDir);\n\nreturn array(\n    'Composer\\\\InstalledVersions' => $vendorDir . '/composer/InstalledVersions.php',\n);\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/composer/InstalledVersions.php"),
        "<?php\nnamespace Composer;\nclass InstalledVersions\n{\n    public static function isInstalled(string $package): bool\n    {\n        return $package === 'known/package';\n    }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
use Composer\InstalledVersions;
$package = $argc > 5 ? 'other/package' : 'known/package';
var_dump(InstalledVersions::isInstalled($package));
var_dump(InstalledVersions::isInstalled('absent/package'));
"#,
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    assert_eq!(text(&run(&dir).stdout), "bool(true)\nbool(false)\n");
}

const MIXED_RECEIVER_CONSTANT_DEFAULT: &str = r####"<?php
namespace K;

interface HttpKernelInterface
{
    public const MAIN_REQUEST = 1;
    public function handle(Req $request, int $type = HttpKernelInterface::MAIN_REQUEST, bool $catch = true): string;
}

final class Req {}

abstract class Base implements HttpKernelInterface
{
    public function handle(Req $request, int $type = HttpKernelInterface::MAIN_REQUEST, bool $catch = true): string
    {
        return "handled $type";
    }
}

final class App extends Base {}

final class Other
{
    public function handle(string $x = 'a'): string { return "other $x"; }
}

function make(int $n): mixed
{
    return $n > 5 ? new Other() : new App();
}

$k = make($argc);
echo $k->handle(new Req()), "\n";
"####;

/// A boxed receiver calling a method with an OMITTED parameter whose default is a constant
/// expression (`int $type = HttpKernelInterface::MAIN_REQUEST`): the dispatch folds the default
/// to its literal. Before, the candidate was dropped and a build without the interpreter (which has no
/// interpreter to answer the call) died as "Call to undefined method".
#[test]
fn no_interpreter_mixed_receiver_call_stages_a_constant_expression_default() {
    let (stdout, heap, dir) = closed_run("cw_const_default", MIXED_RECEIVER_CONSTANT_DEFAULT);
    assert_eq!(stdout, php_stdout(&dir));
    assert_eq!(stdout, "handled 1\n");
    assert!(heap.contains("clean"), "{heap}");
}

const CALLABLE_PARAMETER_THROUGH_BOXED_RECEIVER: &str = r####"<?php
class Resolver
{
    public function run(callable $callable, string $arg): string
    {
        $reflected = new ReflectionFunction($callable(...));
        return $reflected->getNumberOfParameters() . ':' . $callable($arg);
    }

    public function maybe(?callable $callable): string
    {
        return $callable === null ? 'none' : (string) $callable('x');
    }

    public function twice(string $name): string
    {
        return $name . $name;
    }
}

class Other
{
    public function run(string $a, string $b): string
    {
        return $a . $b;
    }
}

function make(int $n): mixed
{
    return $n > 5 ? new Other() : new Resolver();
}

$resolver = make($argc);
$suffix = static fn (string $s): string => $s . '!';
echo $resolver->run($suffix, 'a'), "\n";
echo $resolver->maybe($suffix), "\n";
echo $resolver->maybe(null), "\n";
"####;

/// A `mixed` receiver's candidate call must hand a `callable` parameter the descriptor inside the
/// boxed argument, not the box. The callee's `$callable(...)` and `new ReflectionFunction($callable)`
/// read the box as a descriptor: Symfony's runtime (`GenericRuntime::getResolver()`) died on it.
#[test]
fn no_interpreter_boxed_receiver_passes_a_callable_parameter_its_descriptor() {
    let (stdout, heap, dir) =
        closed_run("cw_callable_param", CALLABLE_PARAMETER_THROUGH_BOXED_RECEIVER);
    assert_eq!(stdout, php_stdout(&dir));
    assert!(heap.contains("clean"), "{heap}");
}

/// A class string handed to a private helper that probes and instantiates its parameter
/// (`$this->addIfExists(Pass::class)` → `if (class_exists($class)) { new $class(); }`) is part of
/// the world. symfony/framework-bundle registers a dozen compiler passes this way, and the
/// no-interpreter console could not build its container without them.
#[test]
fn no_interpreter_class_string_parameter_reaches_the_probed_class() {
    let dir = make_test_dir("cw_param_class_string");
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("src/Pass.php"),
        "<?php\nnamespace App;\nclass Pass { public function name(): string { return 'pass'; } }\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Bundle.php"),
        "<?php\nnamespace App;\nclass Bundle {\n    private array $passes = [];\n    public function build(): array {\n        $this->addIfExists(Pass::class);\n        $this->addIfExists('App\\\\Missing');\n        return $this->passes;\n    }\n    private function addIfExists(string $class): void {\n        if (class_exists($class)) { $this->passes[] = new $class(); }\n    }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $c): void { $f = __DIR__ . '/src/' . substr($c, 4) . '.php'; if (is_file($f)) { require $f; } });\nforeach ((new App\\Bundle())->build() as $p) { echo $p->name(), \"\\n\"; }\necho \"done\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "pass\ndone\n");
}

/// An inherited method that derives a class name from `static::class`
/// (`substr_replace(static::class, '\Configuration', strrpos(static::class, '\\'))`, which is how
/// every Symfony bundle extension finds its `Configuration`) reaches the derived class of each
/// concrete subclass.
#[test]
fn no_interpreter_class_derived_from_static_class_is_part_of_the_world() {
    let dir = make_test_dir("cw_static_class_derived");
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::create_dir_all(dir.join("src/DI")).unwrap();
    fs::write(
        dir.join("src/BaseExtension.php"),
        // In two steps, as Symfony writes it: the second assignment reads the first.
        "<?php\nnamespace App;\nabstract class BaseExtension {\n    public function configuration(): ?object {\n        $class = static::class;\n        $class = substr_replace($class, '\\\\Configuration', strrpos($class, '\\\\'));\n        return class_exists($class) ? new $class() : null;\n    }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/DI/TwigExtension.php"),
        "<?php\nnamespace App\\DI;\nclass TwigExtension extends \\App\\BaseExtension {}\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/DI/Configuration.php"),
        "<?php\nnamespace App\\DI;\nclass Configuration { public function name(): string { return 'twig config'; } }\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $c): void { $f = __DIR__ . '/src/' . str_replace('\\\\', '/', substr($c, 4)) . '.php'; if (is_file($f)) { require $f; } });\n$config = (new App\\DI\\TwigExtension())->configuration();\necho $config === null ? 'none' : $config->name(), \"\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "twig config\n");
}

/// `new ReflectionFunction($closure)` on a closure literal written in a METHOD: its name is
/// `{closure:Bundle::load():N}`, and the `::` there is not a method closure's `Class::method`.
const METHOD_CLOSURE_REFLECTION: &str = r#"<?php
class Def { public array $tags = []; }
class Registry {
    private array $configurators = [];
    public function register(string $attr, callable $c): void { $this->configurators[$attr] = $c; }
    public function inspect(): void {
        foreach ($this->configurators as $attr => $c) {
            $r = new ReflectionFunction($c);
            echo $attr, ": ", $r->getNumberOfParameters(), " ", $r->getParameters()[0]->getType(), "\n";
        }
    }
}
class Bundle {
    public function load(Registry $reg): void {
        $reg->register("A", static function (Def $d) { $d->tags[] = "a"; });
        $reg->register("B", static function (Def $d, object $attr, \ReflectionClass|\ReflectionMethod $m) { $d->tags[] = "b"; });
    }
}
$reg = new Registry();
(new Bundle())->load($reg);
$reg->inspect();
"#;

/// A builtin named by a string that reaches `new ReflectionFunction($f)` through data (twig's
/// `new TwigFunction('max', 'max')`, reflected by `debug:twig`) has a row, and it is internal.
const BUILTIN_REFLECTION_THROUGH_DATA: &str = r#"<?php
class TwigFn { public function __construct(public string $name, public $callable) {} }
$fns = [new TwigFn("max", "max"), new TwigFn("upper", "strtoupper")];
foreach ($fns as $f) {
    $r = new ReflectionFunction($f->callable);
    echo $f->name, ":", $r->getName(), ":", $r->getNumberOfParameters(), ":", $r->isInternal() ? "internal" : "user", "\n";
}
"#;

#[test]
fn no_interpreter_reflection_of_a_builtin_named_through_data() {
    let (stdout, heap, dir) = closed_run("cw_builtin_reflection_data", BUILTIN_REFLECTION_THROUGH_DATA);
    assert_eq!(stdout, php_stdout(&dir), "{heap}");
    assert_eq!(stdout, "max:max:2:internal\nupper:strtoupper:1:internal\n");
}

/// `isAnonymous()` and the closure's scope class answer from the callable: a first-class callable
/// of a static method is not anonymous and is scoped to its class; a closure literal is anonymous.
const CLOSURE_ORIGIN_REFLECTION: &str = r#"<?php
class K { public static function m(): int { return 1; } }
foreach ([K::m(...), fn() => 1, strlen(...)] as $f) {
    $r = new ReflectionFunction($f);
    echo var_export($r->isAnonymous(), true), " ", var_export($r->getClosureScopeClass()?->name, true), " ", var_export($r->getClosureCalledClass()?->name, true), "\n";
}
"#;

#[test]
fn no_interpreter_reflection_reports_closure_origin() {
    let (stdout, heap, dir) = closed_run("cw_closure_origin_reflection", CLOSURE_ORIGIN_REFLECTION);
    assert_eq!(stdout, php_stdout(&dir), "{heap}");
}

/// An interface's doc comment is reflected (`debug:autowiring` prints the first line of
/// `Psr\Log\LoggerInterface`'s, "Describes a logger instance.").
const INTERFACE_DOC_COMMENT: &str = r#"<?php
/**
 * Describes a logger instance.
 */
interface LoggerI { public function log(): void; }
/** A class doc. */
class Impl implements LoggerI { public function log(): void {} }
$n = $argc > 5 ? "Impl" : "LoggerI";
var_dump((new ReflectionClass($n))->getDocComment(), (new ReflectionClass("Impl"))->getDocComment());
"#;

#[test]
fn no_interpreter_reflection_of_an_interface_doc_comment() {
    let (stdout, heap, dir) = closed_run("cw_interface_doc_comment", INTERFACE_DOC_COMMENT);
    assert_eq!(stdout, php_stdout(&dir), "{heap}");
}

/// Every `is_*` type probe is callable by a name built at run time
/// (symfony/dependency-injection's `CheckTypeDeclarationsPass` calls `sprintf('is_%s', $type)`);
/// `is_null`, `is_numeric` and `is_callable` had no wrapper and died "Call to undefined function".
const TYPE_PROBES_BY_RUNTIME_NAME: &str = r#"<?php
foreach (["int", "string", "array", "bool", "float", "object", "iterable", "callable", "null", "numeric", "scalar", "countable"] as $t) {
    $f = sprintf("is_%s", $t);
    echo $t, ":", var_export($f(5), true), " ";
}
$f = "is_callable";
echo var_export($f("strlen"), true), var_export($f("no_such_fn"), true), "\n";
"#;

#[test]
fn no_interpreter_type_probes_by_runtime_name() {
    let (stdout, heap, dir) = closed_run("cw_type_probes_runtime_name", TYPE_PROBES_BY_RUNTIME_NAME);
    assert_eq!(stdout, php_stdout(&dir), "{heap}");
}

#[test]
fn no_interpreter_reflection_of_a_closure_written_in_a_method() {
    let (stdout, heap, dir) = closed_run("cw_method_closure_reflection", METHOD_CLOSURE_REFLECTION);
    assert_eq!(stdout, php_stdout(&dir), "{heap}");
    assert_eq!(stdout, "A: 1 Def\nB: 3 Def\n");
}

/// A class named only as `X::class` is part of a build without the interpreter: a framework instantiates it from
/// the string later (`Route::compile()` calls `$class::compile()` on its `'compiler_class' =>
/// RouteCompiler::class` option), and no loader can bring it in at run time.
#[test]
fn no_interpreter_class_named_only_by_class_constant_is_compiled() {
    let dir = make_test_dir("cw_class_constant_probe");
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("src/Compiler.php"),
        "<?php\nnamespace App;\nclass Compiler { public static function compile(Route $r): string { return 'compiled ' . $r->path; } }\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Route.php"),
        "<?php\nnamespace App;\nclass Route {\n    private array $options;\n    public function __construct(public string $path, array $options = []) { $this->options = array_merge(['compiler_class' => Compiler::class], $options); }\n    public function compile(): string { $class = $this->options['compiler_class']; return $class::compile($this); }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $c): void { $f = __DIR__ . '/src/' . substr($c, 4) . '.php'; if (is_file($f)) { require $f; } });\nvar_dump(class_exists('App\\\\Compiler', false));\necho (new App\\Route('/blog'))->compile(), \"\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "bool(false)\ncompiled /blog\n");
}

/// A class named only inside a project config file -- a `return static function ($c) {...}` the
/// program includes through a computed path, as a bundle's `Resources/config/*.php` -- is part of
/// the world: the file is an include unit, and the classes its body names are walked like any
/// other reference (a Symfony container rebuild checks every service class named there).
#[test]
fn no_interpreter_class_named_in_a_config_file_is_compiled() {
    let dir = make_test_dir("cw_config_file_class");
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("config")).unwrap();
    fs::write(
        dir.join("src/Helper.php"),
        "<?php\nnamespace App;\nclass Helper { public function hi(): string { return 'helper'; } }\n",
    )
    .unwrap();
    fs::write(
        dir.join("config/services.php"),
        "<?php\n\nreturn static function (\\ArrayObject $c) {\n    $c['helper'] = \\App\\Helper::class;\n};\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $c): void { $f = __DIR__ . '/src/' . substr($c, 4) . '.php'; if (is_file($f)) { require $f; } });\n$name = $argc > 5 ? 'other' : 'services';\n$load = require __DIR__ . '/config/' . $name . '.php';\n$c = new ArrayObject();\n$load($c);\n$class = $c['helper'];\necho class_exists($class) ? (new $class())->hi() : 'missing', \"\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "helper\n");
}

/// A first-class callable on a receiver typed by a class nothing declares (an uninstalled
/// package's: symfony/cache's `DoctrineDbalAdapter` does `$this->conn->executeStatement(...)` on a
/// `Doctrine\DBAL\Connection` property) compiles, and behaves as php at run time.
#[test]
fn no_interpreter_first_class_callable_on_an_uninstalled_class_receiver() {
    let dir = make_test_dir("cw_uninstalled_receiver");
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("src/Adapter.php"),
        "<?php\nnamespace App;\nclass Adapter {\n    private \\Missing\\Dependency $conn;\n    public function run(\\Closure $same): bool { return $same($this->conn->go(...)); }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $c): void { $f = __DIR__ . '/src/' . substr($c, 4) . '.php'; if (is_file($f)) { require $f; } });\n$a = new App\\Adapter();\ntry { var_dump($a->run(fn($x) => true)); } catch (\\Error $e) { echo get_class($e), \": \", $e->getMessage(), \"\\n\"; }\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir), "{}", text(&output.stderr));
}

/// A class file whose file scope calls `trigger_deprecation()` (symfony/http-kernel's deprecated
/// `Config/FileLocator.php`) is compiled in a build without the interpreter without that call, reported as a note,
/// instead of being left to an autoloader the binary does not have.
#[test]
fn no_interpreter_class_file_with_a_file_scope_deprecation_is_compiled() {
    let dir = make_test_dir("cw_file_scope_deprecation");
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("src/Old.php"),
        "<?php\nnamespace App;\n\ntrigger_deprecation('app/old', '1.0', 'The \"%s\" class is deprecated.', Old::class);\n\nclass Old { public function hi(): string { return 'old'; } }\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nfunction trigger_deprecation(string $package, string $version, string $message, mixed ...$args): void { @trigger_error($package . ' ' . $version . ': ' . vsprintf($message, $args), E_USER_DEPRECATED); }\nspl_autoload_register(function (string $c): void { $f = __DIR__ . '/src/' . substr($c, 4) . '.php'; if (is_file($f)) { require $f; } });\nfunction make(): App\\Old { return new App\\Old(); }\necho make()->hi(), \"\\n\";\n",
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("without its file-scope `trigger_deprecation()`"), "{stderr}");
    assert!(!stderr.contains("warning: autoload:"), "{stderr}");
    let run_output = run(&dir);
    assert_eq!(text(&run_output.stdout), php_stdout(&dir));
    assert_eq!(text(&run_output.stdout), "old\n");
}

/// A file the program names only through existence probes (`X::class`) that the compiler refuses
/// does not refuse a build without the interpreter: php would load it only if something used it. The build
/// says so in a note, not a warning.
#[test]
fn no_interpreter_refused_probe_only_file_is_a_note() {
    let dir = make_test_dir("cw_probe_only_refused");
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::create_dir_all(dir.join("src")).unwrap();
    // `Missing\Dependency` is installed nowhere, as Doctrine is not for symfony/cache's
    // `DoctrineDbalAdapter`.
    // A class the checker refuses, as php refuses to declare it: it misses `count()`.
    fs::write(
        dir.join("src/Adapter.php"),
        "<?php\nnamespace App;\nclass Adapter implements \\Countable {\n    public function run(): int { return 1; }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $c): void { $f = __DIR__ . '/src/' . substr($c, 4) . '.php'; if (is_file($f)) { require $f; } });\n$known = [App\\Adapter::class => 'adapter'];\necho count($known), \"\\n\";\n",
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("note: autoload:") && stderr.contains("Adapter.php"), "{stderr}");
    assert!(!stderr.contains("warning: autoload:"), "{stderr}");
    assert_eq!(text(&run(&dir).stdout), "1\n");
    // The second build replays the deferral from the memo the first one left: the file is still
    // only probed, so it is still a note. The replay used to warn and refuse the build.
    let output = compile(&dir, &["@never-link-interpreter"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("remembered from an earlier build"), "{stderr}");
    assert!(stderr.contains("note: autoload:") && stderr.contains("Adapter.php"), "{stderr}");
    assert!(!stderr.contains("warning: autoload:"), "{stderr}");
    assert_eq!(text(&run(&dir).stdout), "1\n");
}

/// The probe-only classification reads the program the autoload pass left, not the one the check
/// rounds hand back after a refusal. A refused file whose only mention is an `X::class` inside a
/// function nothing calls (a bundle's `->set('test.client', KernelBrowser::class)`, whose parent
/// class lives in a package that is not installed) is still only probed: a note, not a refusal.
#[test]
fn no_interpreter_probe_only_class_in_uncalled_code_is_a_note() {
    let dir = make_test_dir("cw_probe_only_uncalled");
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::create_dir_all(dir.join("src")).unwrap();
    // A class the checker refuses, as php refuses to declare it: it misses `count()`.
    fs::write(
        dir.join("src/Adapter.php"),
        "<?php\nnamespace App;\nclass Adapter implements \\Countable {\n    public function run(): int { return 1; }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $c): void { $f = __DIR__ . '/src/' . substr($c, 4) . '.php'; if (is_file($f)) { require $f; } });\nclass Cfg {\n    public array $s = [];\n    public function set(string $id, string $class): static { $this->s[$id] = $class; return $this; }\n}\nfunction register(Cfg $c): void {\n    $c->set('adapter', App\\Adapter::class);\n}\necho \"ok\\n\";\n",
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("note: autoload:") && stderr.contains("Adapter.php"), "{stderr}");
    assert!(!stderr.contains("warning: autoload:"), "{stderr}");
    assert_eq!(text(&run(&dir).stdout), "ok\n");
}

/// Without `--heap-size`, a CLI program gets php's default `memory_limit` (128 MB), as a `--web`
/// one already did: the old 8 MB default exhausted while the Symfony console rebuilt its
/// container. 20 MB of live strings fit, as they do under `php -n`.
#[test]
fn cli_default_heap_is_phps_memory_limit() {
    let dir = make_test_dir("cli_default_heap");
    fs::write(
        dir.join("main.php"),
        "<?php\n$parts = [];\nfor ($i = 0; $i < 20; $i++) { $parts[] = str_repeat(chr(65 + $i % 26), 1048576); }\necho count($parts), ' ', strlen(implode('', $parts)), \"\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &[]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "20 20971520\n");
}

/// A data file of the project (`<?php return [...];`) reached through a path computed at run time
/// is answered by a compiled unit. Symfony's kernel requires `$this->getBundlesPath()` and the
/// intl polyfills `__DIR__.'/Resources/unidata/'.$name.'.php'` through a variable; nothing at the
/// include site names the file, and the no-interpreter console died on both.
#[test]
fn no_interpreter_runtime_computed_path_reaches_a_project_data_file() {
    let dir = make_test_dir("cw_data_units");
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::create_dir_all(dir.join("data")).unwrap();
    fs::write(dir.join("data/table.php"), "<?php\n\nreturn ['a' => 1, 'b' => [2, 3]];\n").unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nfunction table(string $name): array { $file = __DIR__ . '/data/' . $name . '.php'; return require $file; }\n$name = $argc > 5 ? 'other' : 'table';\n$t = table($name);\necho $t['a'], ' ', implode(',', $t['b']), \"\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
    assert_eq!(text(&output.stdout), "1 2,3\n");
    assert!(text(&output.stderr).contains("leak summary: clean"), "{}", text(&output.stderr));
}

/// A data file the build compiled and the program writes again is read again, as
/// `SodiumVault::seal()`, `remove()` and a key rotation do (the compiled value would drop the
/// names written since the build); one that now holds code is a failed `include` (a warning and
/// `false`) rather than the old value, and fatal under `require`; and `opcache.validate_timestamps=0` keeps the compiled value, as php does.
#[test]
fn no_interpreter_built_data_file_is_read_again_once_rewritten() {
    let dir = make_test_dir("cw_data_rewritten");
    fs::create_dir_all(dir.join("vault")).unwrap();
    let seed = || {
        fs::write(dir.join("vault/list.php"), "<?php\n\nreturn ['A' => null];\n").unwrap();
        fs::write(dir.join("vault/key.php"), "<?php\n\nreturn \"initial-key\";\n").unwrap();
        fs::write(dir.join("vault/other.php"), "<?php\n\nreturn str_repeat('o', 2);\n").unwrap();
    };
    seed();
    fs::write(
        dir.join("main.php"),
        r#"<?php
function load(string $name): mixed { return include __DIR__.'/vault/'.$name.'.php'; }
function store(string $name, string $value): void { file_put_contents(__DIR__.'/vault/'.$name.'.php', "<?php\n\nreturn $value;\n"); }
echo json_encode(load('list')), ' ', load('key'), "\n";
store('list', "['A' => null, 'B' => null]");
echo json_encode(load('list')), "\n";
store('list', "['A' => null, 'B' => null, 'C' => null]");
echo json_encode(load('list')), "\n";
store('list', "['A' => null, 'C' => null]");
echo json_encode(load('list')), "\n";
store('key', '"rotated-key"');
echo load('key'), "\n";
// The bytes of `other.php`, a unit: the twin runs it for this path too.
store('list', "str_repeat('o', 2)");
echo json_encode(load('list')), "\n";
if ($argc > 1) {
    store('list', '[PHP_VERSION]');
    echo json_encode($argv[1] === 'require' ? require __DIR__.'/vault/list.php' : load('list')), "\n";
}
"#,
    )
    .unwrap();
    let expected = "{\"A\":null} initial-key\n{\"A\":null,\"B\":null}\n{\"A\":null,\"B\":null,\"C\":null}\n{\"A\":null,\"C\":null}\nrotated-key\n\"oo\"\n";

    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), expected);
    assert!(text(&output.stderr).contains("leak summary: clean"), "{}", text(&output.stderr));
    seed();
    assert_eq!(php_stdout(&dir), expected);

    seed();
    let refused = Command::new(dir.join("main")).arg("code").current_dir(&dir).output().unwrap();
    assert!(refused.status.success());
    let stdout = text(&refused.stdout);
    assert!(stdout.contains("list.php): the file's content was not compiled into this program, rebuild it"), "{stdout}");
    assert!(stdout.ends_with("false\n"), "{stdout}");
    seed();
    let required = Command::new(dir.join("main")).arg("require").current_dir(&dir).output().unwrap();
    assert!(!required.status.success());
    assert!(text(&required.stdout).contains("it changed since the build"), "{}", text(&required.stdout));
    assert!(text(&required.stdout).ends_with("rebuild the program\n"), "{}", text(&required.stdout));

    seed();
    compile_ok(
        &dir,
        &["@never-link-interpreter", "--ini", "opcache.enable_cli=1", "--ini", "opcache.validate_timestamps=0"],
    );
    let cached = run(&dir);
    assert_eq!(
        text(&cached.stdout),
        "{\"A\":null} initial-key\n{\"A\":null}\n{\"A\":null}\n{\"A\":null}\ninitial-key\n{\"A\":null}\n"
    );
}

/// The order a path the build never saw is answered in: the unit compiled from the same bytes,
/// else the data reader, and either way the path counts as included for `_once` afterwards.
/// Compared with php for `_once` after plain forms, a data file read twice, and copies rewritten
/// with the same and with other bytes.
#[test]
fn no_interpreter_foreign_files_keep_php_once_order_and_contents() {
    let dir = make_test_dir("cw_foreign_order");
    fs::create_dir_all(dir.join("cache")).unwrap();
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::write(dir.join("cache/routes.php"), "<?php\nreturn ['home' => '/'];\n").unwrap();
    fs::write(dir.join("cache/code.php"), "<?php\nreturn str_repeat('r', 3);\n").unwrap();
    fs::write(
        dir.join("cache/preload.php"),
        "<?php\nopcache_compile_file(__DIR__ . '/routes.php');\nopcache_compile_file(__DIR__ . '/code.php');\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/acme/Loader.php"),
        r#"<?php
function show(mixed $v): void { echo json_encode($v), "\n"; }
function run(string $base, int $repeat): void {
    $out = $base . '/out';
    @mkdir($out);
    file_put_contents($out . '/code2.php', file_get_contents($base . '/cache/code.php'));
    foreach (['routes', 'code'] as $name) {
        $copy = $out . '/' . $name . '.php';
        file_put_contents($copy, file_get_contents($base . '/cache/' . $name . '.php'));
        show(include $copy);
        show(include_once $copy);
        show(require $copy);
        show(require_once $copy);
        $twice = $out . '/' . $name . '2.php';
        file_put_contents($twice, file_get_contents($base . '/cache/' . $name . '.php'));
        show(require_once $twice);
        show(require_once $twice);
        show(include $twice);
    }
    $data = $out . '/data.php';
    file_put_contents($data, "<?php\nreturn ['first'];\n");
    show(include_once $data);
    show(include_once $data);
    show(include $data);
    show(include $data);
    file_put_contents($data, "<?php\nreturn ['second'];\n");
    show(require $data);
    file_put_contents($out . '/routes.php', "<?php\nreturn ['rewritten'];\n");
    show(require $out . '/routes.php');
    show(require_once $out . '/routes.php');
    for ($i = 0; $i < $repeat; $i++) { $v = include $out . '/code2.php'; $w = include $data; }
}
"#,
    )
    .unwrap();
    fs::write(dir.join("main.php"), "<?php\nrequire __DIR__ . '/vendor/acme/Loader.php';\nrun(__DIR__, $argc);\n")
        .unwrap();
    let preload = format!("opcache.preload={}", dir.join("cache/preload.php").display());
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug", "--ini", "opcache.enable_cli=1", "--ini", &preload]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir), "{}", text(&output.stderr));
        // The twin's `$included` record lives to the end; repeating the includes must add nothing.
    let summary = |out: &Output| {
        let err = text(&out.stderr);
        err.lines().find(|line| line.contains("leak summary")).expect("heap summary").to_string()
    };
    let repeated = Command::new(dir.join("main")).args(["a", "b", "c", "d", "e"]).current_dir(&dir).output().unwrap();
    assert_eq!(summary(&repeated), summary(&output));
}

/// A literal `require` inside a method stays a run-time include (the resolver only inlines one
/// at the top level), and a no-interpreter binary has no interpreter to run it. Its file is
/// compiled as an include unit like a preloaded one. `Composer\InstalledVersions` reads
/// `installed.php` this way, and the compiled Symfony console died there on every command.
#[test]
fn no_interpreter_literal_require_inside_a_method_runs_its_compiled_unit() {
    let dir = make_test_dir("cw_method_require");
    fs::write(
        dir.join("data.php"),
        "<?php\nreturn ['root' => ['pretty_version' => 'v1.2'], 'n' => 3];\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nclass Versions {\n    private static $installed = null;\n    public static function get(): array {\n        if (self::$installed === null) { self::$installed = require __DIR__ . '/data.php'; }\n        return self::$installed;\n    }\n}\necho Versions::get()['root']['pretty_version'], ' ', Versions::get()['n'], \"\\n\";\n// An entry that ends with a top-level return, as bin/console does: the unit must not be\n// placed after it, where the optimizer drops it.\nreturn 1;\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
    assert_eq!(text(&output.stdout), "v1.2 3\n");
    assert!(text(&output.stderr).contains("leak summary: clean"), "{}", text(&output.stderr));
}

/// `get_defined_vars()` after a no-interpreter `extract()` lists the keys that named no compiled
/// local too, and never the compiler's own extract temporaries: they are variables of the frame
/// for php. A template renderer extracts its context and hands the scope on this way.
#[test]
fn no_interpreter_defined_vars_list_what_extract_created() {
    let source = "<?php\nfunction scope(array $context): array { $own = 1; extract($context, EXTR_SKIP); return get_defined_vars(); }\n$vars = scope(['own' => 9, 'extra' => 'x', 'n' => $argc]);\nksort($vars);\necho implode(',', array_keys($vars)), ' ', $vars['own'], $vars['extra'], \"\\n\";\n";
    let (stdout, heap, dir) = closed_run("cw_defined_vars_extract", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert_eq!(stdout, "context,extra,n,own 1x\n");
    assert!(heap.contains("leak summary: clean"), "{heap}");
}

/// A method that includes a template through a computed path renders it in its own scope: the
/// template reads the extracted context, `$this` and a private method, and includes a stylesheet
/// the same way. Symfony's `HtmlErrorRenderer` renders its error pages exactly like this; the
/// no-interpreter binary answered every one of them with an empty 404 body.
#[test]
fn no_interpreter_computed_template_include_runs_in_the_callers_scope() {
    let dir = make_test_dir("cw_scoped_templates");
    fs::create_dir_all(dir.join("lib/Renderer")).unwrap();
    fs::create_dir_all(dir.join("lib/Resources/views")).unwrap();
    fs::create_dir_all(dir.join("lib/Resources/assets")).unwrap();
    fs::write(
        dir.join("lib/Renderer/Html.php"),
        "<?php\nnamespace Lib\\Renderer;\nclass Html {\n    private string $charset = 'UTF-8';\n    public function render(string $status, array $items): string { return $this->include('views/page.html.php', ['status' => $status, 'items' => $items]); }\n    private function escape(string $text): string { return htmlspecialchars($text, \\ENT_QUOTES, $this->charset); }\n    private function include(string $name, array $context = []): string {\n        extract($context, \\EXTR_SKIP);\n        ob_start();\n        include is_file(\\dirname(__DIR__).'/Resources/'.$name) ? \\dirname(__DIR__).'/Resources/'.$name : $name;\n        return trim(ob_get_clean());\n    }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("lib/Resources/views/page.html.php"),
        "<html><head><meta charset=\"<?= $this->charset; ?>\"><?= $this->include('views/count.html.php', $context); ?><style><?= $this->include('assets/page.css'); ?></style></head>\n<body><h1><?= $this->escape($status); ?></h1>\n<?php $count = 0; foreach ($items as $index => $item) { $count++; ?>\n<li data-i=\"<?= $index; ?>\"><?= $this->escape($item); ?></li>\n<?php } ?>\n<p><?= $count, ' item', 1 === $count ? '' : 's'; ?><?= isset($missing) ? ' missing' : ''; ?></p>\n</body></html>\n",
    )
    .unwrap();
    // Reads `$context`, a parameter of the including method, as Symfony's exception page does.
    fs::write(
        dir.join("lib/Resources/views/count.html.php"),
        "<?php $context['items'][] = 'mine'; ?><i><?= count($context), count($items), count($context['items']); ?></i>\n",
    )
    .unwrap();
    fs::write(dir.join("lib/Resources/assets/page.css"), "body { color: #333; }\n").unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/lib/Renderer/Html.php';\n$items = $argc > 5 ? [] : ['a<b', 'c'];\necho (new \\Lib\\Renderer\\Html())->render('Not Found & gone', $items), \"\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    let stdout = text(&output.stdout);
    assert_eq!(stdout, php_stdout(&dir), "{}", text(&output.stderr));
    assert!(stdout.contains("<style>body { color: #333; }</style>"), "{stdout}");
    assert!(stdout.contains("<li data-i=\"0\">a&lt;b</li>"), "{stdout}");
    assert!(text(&output.stderr).contains("leak summary: clean"), "{}", text(&output.stderr));
}

/// `new ReflectionMethod($closure, '__invoke')` reflects `Closure::__invoke` with the closure's own
/// signature, and like any internal method's its parameters show no default value. Twig's
/// `debug:twig` reads every closure filter this way and died with `Class "Closure" does not exist`.
#[test]
fn no_interpreter_reflection_method_of_a_closure_invoke() {
    let source = "<?php\nclass Ext { public function filters(): array { return ['up' => function (string $value, int $times = 2, ?string $sep = null): string { return str_repeat(strtoupper($value), $times); }]; } }\nforeach ((new Ext())->filters() as $name => $cb) {\n    $refl = new \\ReflectionMethod($cb, '__invoke');\n    echo $name, ': ', $refl->getName(), ' ', $refl->class, ' ', $refl->getNumberOfParameters(), '/', $refl->getNumberOfRequiredParameters(), ' ', (string) $refl->getReturnType(), \"\\n\";\n    foreach ($refl->getParameters() as $param) { echo '  ', $param->getName(), $param->isOptional() ? '?' : '', $param->isDefaultValueAvailable() ? ' = ' . json_encode($param->getDefaultValue()) : '', \"\\n\"; }\n}\n";
    let (stdout, heap, dir) = closed_run("cw_reflection_closure_invoke", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert_eq!(stdout, "up: __invoke Closure 3/1 string\n  value\n  times?\n  sep?\n");
    assert!(heap.contains("leak summary: clean"), "{heap}");
}

/// A `$this->method(...)` closure is reflected like its method: `ReflectionFunction` and
/// `ReflectionMethod($closure, '__invoke')` find it by its receiver's class. The descriptor was
/// named `object::method`, which names no class ("Function object::createtranslatable() does not
/// exist" from Twig's `debug:twig`).
#[test]
fn no_interpreter_reflection_of_a_method_first_class_callable() {
    let source = "<?php\nclass Ext {\n    public function getFilters(): array { return ['trans' => $this->createTranslatable(...)]; }\n    public function createTranslatable(string $message, array $parameters = [], ?string $domain = null): string { return $message . count($parameters) . ($domain ?? '-'); }\n}\nforeach ((new Ext())->getFilters() as $name => $cb) {\n    $r = new \\ReflectionMethod($cb, '__invoke');\n    echo $name, ' ', $r->getNumberOfParameters(), '/', $r->getNumberOfRequiredParameters(), \"\\n\";\n    foreach ($r->getParameters() as $p) { echo '  ', $p->getName(), \"\\n\"; }\n    $f = new \\ReflectionFunction($cb);\n    echo $f->getName(), ' ', $f->getNumberOfParameters(), ' ', $cb('m', [1]), \"\\n\";\n}\n";
    let (stdout, heap, dir) = closed_run("cw_reflection_method_callable", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert_eq!(stdout, "trans 3/1\n  message\n  parameters\n  domain\ncreateTranslatable 3 m1-\n");
    assert!(heap.contains("leak summary: clean"), "{heap}");
}

/// A variadic parameter reflects no default value, builtin or user: Twig's `debug:twig` printed
/// `max(value, values = [])` where php prints `max(value, values)`.
#[test]
fn no_interpreter_variadic_parameters_reflect_no_default() {
    let source = "<?php\nfunction mine(int $a, string ...$rest): int { return $a + count($rest); }\nforeach (['max', 'min', 'mine', 'sprintf'] as $fn) {\n    $r = new \\ReflectionFunction($fn);\n    $parts = [];\n    foreach ($r->getParameters() as $p) {\n        $parts[] = ($p->isVariadic() ? '...' : '') . $p->getName() . ($p->isDefaultValueAvailable() ? ' = ' . json_encode($p->getDefaultValue()) : '') . ($p->isOptional() ? '?' : '');\n    }\n    echo $fn, '(', implode(', ', $parts), \")\\n\";\n}\n";
    let (stdout, heap, dir) = closed_run("cw_variadic_no_default", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert!(stdout.contains("max(value, ...values?)"), "{stdout}");
    assert!(heap.contains("leak summary: clean"), "{heap}");
}

/// `['Closure', 'fromCallable']` called at run time builds the closure: Symfony's container uses it
/// as a service factory (`$factory(...$arguments)`), and `lint:container` died with "callable array
/// did not resolve to an invokable target" because `Closure` is no compiled class.
#[test]
fn no_interpreter_runtime_closure_from_callable_factory() {
    let source = "<?php\nclass Lazy { public static function fromCallable(callable $cb, mixed ...$args): string { return 'lazy:' . $cb(...$args); } }\nfunction make(array|string $factory, array $arguments): mixed { return $factory(...$arguments); }\n$names = $argc > 5 ? ['X', 'y'] : ['Closure', 'fromCallable'];\n$c = make($names, ['strtoupper']);\necho get_class($c), ' ', $c('abc'), \"\\n\";\necho make([Lazy::class, 'fromCallable'], ['strrev', 'xyz']), \"\\n\";\n";
    let (stdout, heap, dir) = closed_run("cw_closure_from_callable_factory", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert_eq!(stdout, "Closure ABC\nlazy:zyx\n");
    assert!(heap.contains("leak summary: clean"), "{heap}");
}

/// `Closure::fromCallable([$this, 'protectedMethod'])` converts with its caller's access, whether
/// written directly over a dynamic value or reached as a run-time `['Closure', 'fromCallable']`
/// factory: Symfony's `container.getenv` service wraps the protected `[$container, 'getEnv']`,
/// and `lint:container` died with "cannot access protected method ContainerBuilder::getEnv()".
#[test]
fn no_interpreter_closure_from_callable_keeps_the_callers_access() {
    let source = "<?php\nclass Base {\n    protected function getEnv(string $name): string { return 'base:' . $name; }\n    public function create(array $factory, array $arguments): mixed { return $factory(...$arguments); }\n}\nclass Builder extends Base {\n    protected function getEnv(string $name): string { return 'builder:' . $name; }\n    public function wrap(mixed $callable): \\Closure { return \\Closure::fromCallable($callable); }\n    public function direct(): \\Closure { return $this->wrap($GLOBALS['argc'] > 5 ? 'strlen' : [$this, 'getEnv']); }\n    public function factory(): \\Closure { return $this->create([\\Closure::class, 'fromCallable'], [[$this, 'getEnv']]); }\n}\n$b = new Builder();\necho $b->direct()('A'), ' ', $b->factory()('B'), \"\\n\";\n";
    let (stdout, heap, dir) = closed_run("cw_from_callable_access", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert_eq!(stdout, "builder:A builder:B\n");
    assert!(heap.contains("leak summary: clean"), "{heap}");
}

/// `is_a($interface, $parentInterface, true)` and `is_subclass_of()` over run-time interface NAMES
/// walk what the interface extends: they answered false, and Symfony's `lint:container` reported
/// its DI `ContainerInterface` as incompatible with PSR's `ContainerInterface`.
#[test]
fn no_interpreter_runtime_is_a_between_interface_names() {
    let source = "<?php\nnamespace Psr { interface Base { public function get(string $id); } }\nnamespace Sym { interface Child extends \\Psr\\Base { public function set(string $id): void; } class Impl implements Child { public function get(string $id) { return $id; } public function set(string $id): void {} } }\nnamespace {\n    function check(string $class, string $type): string { return is_a($class, $type, true) ? 'y' : 'n'; }\n    $keep = new Sym\\Impl();\n    $pairs = [['Sym\\Child', 'Psr\\Base'], ['Sym\\Impl', 'Psr\\Base'], ['Sym\\Impl', 'Sym\\Child'], ['Psr\\Base', 'Sym\\Child'], ['Sym\\Child', 'Sym\\Child'], ['Sym\\Child', 'Sym\\Impl']];\n    foreach ($pairs as [$c, $t]) { echo check($c, $t), is_subclass_of($c, $t) ? 'y' : 'n', ' '; }\n    echo get_class($keep), \"\\n\";\n}\n";
    let (stdout, heap, dir) = closed_run("cw_is_a_interface_names", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert_eq!(stdout, "yy yy yy nn yn nn Sym\\Impl\n");
    assert!(heap.contains("leak summary: clean"), "{heap}");
}

/// `ReflectionClass('Closure')` and `ReflectionMethod('Closure', 'fromCallable')` reflect php's
/// signature in a program that names the factory at run time: Symfony's `lint:container` checks
/// its `['Closure', 'fromCallable']` factories this way and threw `Class "Closure" does not exist`.
#[test]
fn no_interpreter_reflection_of_closure_from_callable() {
    let source = "<?php\n$class = $argc > 5 ? 'X' : 'Closure';\ntry {\n    $r = new \\ReflectionClass($class);\n    echo $r->getName(), ' ', $r->isFinal() ? 'final' : '', ' ', $r->isInternal() ? 'internal' : '', \"\\n\";\n    $m = $r->getMethod('fromCallable');\n    echo $m->getName(), ' ', $m->isStatic() ? 'static' : '', ' ', $m->getNumberOfParameters(), \"\\n\";\n    foreach ($m->getParameters() as $p) { echo '  ', $p->getName(), ' ', (string) $p->getType(), \"\\n\"; }\n    echo (string) $m->getReturnType(), \"\\n\";\n    $m2 = new \\ReflectionMethod($class, 'fromCallable');\n    echo $m2->class, '::', $m2->name, \"\\n\";\n} catch (\\Throwable $e) { echo get_class($e), ': ', $e->getMessage(), \"\\n\"; }\n";
    let (stdout, heap, dir) = closed_run("cw_reflection_closure_class", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert_eq!(stdout, "Closure final internal\nfromCallable static 1\n  callback callable\nClosure\nClosure::fromCallable\n");
    assert!(heap.contains("leak summary: clean"), "{heap}");
}

/// `class_alias()` with run-time names (Laravel's AliasLoader reads them from config) registers an
/// alias the by-name lookups resolve: `new $alias`, `$alias::CONST`, `class_exists($alias)`, and a
/// second alias of an alias. An unknown original or a name already in use answers false.
#[test]
fn no_interpreter_runtime_class_alias_resolves_through_the_by_name_lookups() {
    let dir = make_test_dir("cw_runtime_class_alias");
    fs::create_dir_all(dir.join("src/App")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . str_replace(\"\\\\\", \"/\", $class) . \".php\";\n    if (is_file($file)) { require $file; }\n});\nclass Loader {\n    public function __construct(private array $aliases) {}\n    public function register(): void {\n        foreach ($this->aliases as $alias => $class) { var_dump(@class_alias($class, $alias)); }\n    }\n}\n$aliases = ['Svc' => App\\Service::class, 'Other' => 'App\\Missing'];\nif ($argc > 5) { $aliases['Svc'] = 'App\\Nope'; }\n(new Loader($aliases))->register();\n$name = $argc > 5 ? 'x' : 'Svc';\nvar_dump(class_exists($name), class_exists('svc'), class_exists('Other'));\n$o = new $name();\necho get_class($o), \" \", $o->hello(), \" \", $name::KIND, \"\\n\";\nvar_dump(@class_alias($name, 'Svc2'), @class_alias('App\\\\Service', $name));\n$n2 = 'Svc' . ($argc > 5 ? '' : '2');\n$p = new $n2();\nvar_dump($p instanceof App\\Service);\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/App/Service.php"),
        "<?php\nnamespace App;\nclass Service {\n    public const KIND = \"svc\";\n    public function hello(): string { return \"hi\"; }\n}\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
    assert!(text(&output.stderr).contains("HEAP DEBUG: leak summary: clean"));
}

/// A class file that declares its class only under a run-time condition (nunomaduro/collision's
/// PHPUnit subscriber, under `if (class_exists(Version::class) && (int) Version::series() >= 10)`)
/// is compiled: the condition is checked on the class's first use, which raises php's
/// `Class "X" not found` when it does not hold. A build without the interpreter has no autoloader to leave it to.
#[test]
fn no_interpreter_conditionally_declared_class_checks_its_condition_on_first_use() {
    let dir = make_test_dir("cw_conditional_class");
    fs::create_dir_all(dir.join("src/Runner")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . str_replace(\"\\\\\", \"/\", $class) . \".php\";\n    if (is_file($file)) { require $file; }\n});\nuse Runner\\Version;\nif (class_exists(Version::class) && (int) Version::series() >= 10) {\n    echo Subscriber::register(), \"\\n\";\n}\ntry { echo Legacy::register(), \"\\n\"; } catch (Error $e) { echo get_class($e), \": \", $e->getMessage(), \"\\n\"; }\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Runner/Version.php"),
        "<?php\nnamespace Runner;\nfinal class Version {\n    public static function series(): string { return implode('.', array_slice(explode('.', '12.5.40'), 0, 2)); }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Subscriber.php"),
        "<?php\nuse Runner\\Version;\nif (class_exists(Version::class) && (int) Version::series() >= 10) {\n    final class Subscriber { public static function register(): string { return 'registered'; } }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Legacy.php"),
        "<?php\nuse Runner\\Version;\nif ((int) Version::series() < 10) {\n    final class Legacy { public static function register(): string { return 'legacy'; } }\n}\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
    assert!(text(&output.stderr).contains("HEAP DEBUG: leak summary: clean"), "{}", text(&output.stderr));
}

/// php-parser's `Lexer.php` requires `compatibility_tokens.php`, whose
/// `if (!function_exists('PhpParser\defineCompatibilityTokens')) { function ...; defineCompatibilityTokens(); }`
/// declares the function and calls it under one guard. The call runs on the lexer's first use,
/// as php runs it when the autoloader includes the file; the mixed `if` left the file to the
/// autoloader.
#[test]
fn no_interpreter_guarded_function_declared_and_called_in_one_if_runs_on_first_use() {
    let dir = make_test_dir("cw_guarded_fn_call");
    fs::create_dir_all(dir.join("src/PhpParser")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . str_replace(\"\\\\\", \"/\", $class) . \".php\";\n    if (is_file($file)) { require $file; }\n});\necho defined('T_ELEPHC_COMPAT') ? 'early' : 'late', \"\\n\";\n$lexer = new PhpParser\\Lexer();\necho $lexer->token(), \"\\n\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/PhpParser/compatibility_tokens.php"),
        "<?php\nnamespace PhpParser;\nif (!\\function_exists('PhpParser\\defineCompatibilityTokens')) {\n    function defineCompatibilityTokens(): void {\n        if (!\\defined('T_ELEPHC_COMPAT')) { \\define('T_ELEPHC_COMPAT', -1); }\n    }\n    defineCompatibilityTokens();\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/PhpParser/Lexer.php"),
        "<?php\nnamespace PhpParser;\nrequire __DIR__ . '/compatibility_tokens.php';\nclass Lexer {\n    public function token(): string { return 'token ' . \\constant('T_ELEPHC_COMPAT'); }\n}\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
}

/// A LITERAL name no compiled class carries (`class_exists('svc')`) is looked up in the run-time
/// `class_alias()` table too, when the program registers aliases: it was folded to false.
#[test]
fn no_interpreter_literal_class_exists_sees_a_runtime_alias() {
    let dir = make_test_dir("cw_literal_alias");
    fs::write(dir.join("main.php"), "<?php\nnamespace App { class Service { public const KIND = \"svc\"; public function hello(): string { return \"hi\"; } } }\nnamespace {\nclass Loader {\n    public function __construct(private array $aliases) {}\n    public function register(): void {\n        foreach ($this->aliases as $alias => $class) { var_dump(@class_alias($class, $alias)); }\n    }\n}\n$aliases = ['Svc' => App\\Service::class, 'Other' => 'App\\Missing'];\n(new Loader($aliases))->register();\n$name = $argc > 5 ? 'x' : 'Svc';\nvar_dump(class_exists($name), class_exists('svc'), class_exists('Other'));\n$o = new $name();\necho get_class($o), \" \", $o->hello(), \" \", $name::KIND, \"\\n\";\nvar_dump(@class_alias($name, 'Svc2'), @class_alias('App\\\\Service', $name));\n}\n").unwrap();
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
    assert!(text(&output.stderr).contains("HEAP DEBUG: leak summary: clean"), "{}", text(&output.stderr));
}

/// nikic/php-parser's `Internal/TokenPolyfill.php` declares `class TokenPolyfill extends \PhpToken`
/// (on php 8) and `Token extends Internal\TokenPolyfill`: the parent `PhpToken`, which the compiler
/// supplies, must count as known when the file is autoloaded, or the polyfill was dropped and
/// `Token` deferred.
#[test]
fn no_interpreter_autoloaded_class_extending_php_token_is_compiled() {
    let dir = make_test_dir("cw_php_token");
    fs::create_dir_all(dir.join("src/Parser/Internal")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . str_replace(\"\\\\\", \"/\", $class) . \".php\";\n    if (is_file($file)) { require $file; }\n});\n$tokens = Parser\\Token::tokenize('<?php echo 1;');\necho get_class($tokens[1]), ' ', $tokens[1]->text, ' ', $tokens[1]->getEndPos(), \"\\n\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Parser/Internal/TokenPolyfill.php"),
        "<?php\nnamespace Parser\\Internal;\nif (\\PHP_VERSION_ID >= 80000) {\n    class TokenPolyfill extends \\PhpToken {}\n    return;\n}\nclass TokenPolyfill {\n    private const IGNORABLE = [\\T_WHITESPACE => true];\n    public function isIgnorable(): bool { return isset(self::IGNORABLE[0]); }\n    public function __toString(): string { return ''; }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/Parser/Token.php"),
        "<?php\nnamespace Parser;\nclass Token extends Internal\\TokenPolyfill {\n    public function getEndPos(): int { return $this->pos + \\strlen($this->text); }\n}\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
}

/// `extract($this->code['use'], EXTR_OVERWRITE | EXTR_REFS)` (laravel/serializable-closure's
/// `Native::__unserialize()`) binds each local the function spells to the array's element, so a
/// write through the local reaches the array: it needed the interpreter's scope. The bindings are
/// two element references into one property array, which leaked that array (bead elephc-872).
#[test]
fn no_interpreter_extract_by_reference_binds_the_elements() {
    let dir = make_test_dir("cw_extract_refs");
    fs::write(dir.join("main.php"), "<?php\nclass Native {\n    public $code = [];\n    public function unserialize(array $use): string {\n        $greeting = '';\n        $n = 0;\n        $this->code['use'] = $use;\n        extract($this->code['use'], EXTR_OVERWRITE | EXTR_REFS);\n        $before = $greeting . ' ' . $n;\n        $greeting .= '!';\n        $n = $n * 2;\n        return $before . ' ' . json_encode($this->code['use']);\n    }\n    public function plain(array $vars): string {\n        $x = null;\n        extract($vars, EXTR_SKIP);\n        return $x ?? 'none';\n    }\n}\n$o = new Native();\necho $o->unserialize(['greeting' => 'hi', 'n' => 21, 'other' => 1]), \"\\n\";\n\n").unwrap();
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
    assert!(text(&output.stderr).contains("HEAP DEBUG: leak summary: clean"), "{}", text(&output.stderr));
}

/// Under an 8.5 profile php 8.6's `SortDirection` is a free name, which symfony/polyfill-php86's
/// stub declares: the autoloader loads it (it took the catalogued 8.6 enum as already declared),
/// and a reflected parameter default `SortDirection::Ascending` (Laravel's
/// `BelongsToMany::orderByPivot()`) is that enum's case.
#[test]
fn no_interpreter_newer_builtin_enum_name_is_autoloaded_from_its_polyfill() {
    let dir = make_test_dir("cw_sort_direction");
    fs::create_dir_all(dir.join("src/App")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . str_replace(\"\\\\\", \"/\", $class) . \".php\";\n    if (is_file($file)) { require $file; }\n});\n$m = new ReflectionMethod(App\\Relation::class, 'orderByPivot');\n$d = $m->getParameters()[1]->getDefaultValue();\nvar_dump($d === SortDirection::Ascending, $d->name);\necho (new App\\Relation())->orderByPivot('x'), \"\\n\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/SortDirection.php"),
        "<?php\nif (\\PHP_VERSION_ID < 80600 && \\PHP_VERSION_ID >= 80100) {\n    enum SortDirection\n    {\n        case Ascending;\n        case Descending;\n    }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/App/Relation.php"),
        "<?php\nnamespace App;\nuse SortDirection;\nclass Relation {\n    public function orderByPivot($column, $direction = SortDirection::Ascending): string {\n        return $column . ' ' . ($direction === SortDirection::Ascending ? 'asc' : 'desc');\n    }\n}\n",
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter", "--php-version", "8.5"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
}

/// Compiles `source` no-interpreter, runs it and returns (ours, php's) stdout.
fn closed_vs_php(prefix: &str, source: &str) -> (String, String) {
    let dir = make_test_dir(prefix);
    fs::write(dir.join("main.php"), source).unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    let output = run(&dir);
    (text(&output.stdout), php_stdout(&dir))
}

/// `!$r instanceof C || $r->prop` in an `if`: the right operand runs once the left proved the
/// class, so the property read is on `C` (symfony/framework-bundle's `ConsoleProfilerListener`
/// reads `CliRequest::$command` off a `?Request`). The condition tree lowered the right operand
/// with the declared class and the backend refused "prop_get for dynamic or missing property".
#[test]
fn no_interpreter_instanceof_narrows_the_right_operand_of_a_condition() {
    let (ours, php) = closed_vs_php(
        "cw_cond_narrow",
        r#"<?php
class Req { public $x = 1; }
class CliReq extends Req { public function __construct(public string $command = 'a') {} }
class Stack { function cur(): ?Req { return new CliReq('a'); } }
class L {
    public function __construct(private Stack $s) {}
    function f(string $cmd) {
        $request = $this->s->cur();
        if (!$request instanceof CliReq || $request->command !== $cmd) { return 'no'; }
        return 'yes';
    }
    function g(string $cmd) {
        $request = $this->s->cur();
        if ($request instanceof CliReq && $request->command === $cmd) { return 'yes'; }
        return 'no';
    }
}
$l = new L(new Stack);
echo $l->f('a'), $l->f('b'), $l->g('a'), $l->g('b'), "\n";
"#,
    );
    assert_eq!(ours, php);
}

/// `~$value` over a `mixed` holding an integer (a `foreach` key), as `ErrorHandler::setLoggers()`
/// does. The unary lowered to a one-operand runtime call no backend implements.
#[test]
fn no_interpreter_bitwise_not_of_a_mixed_integer() {
    let (ours, php) = closed_vs_php(
        "cw_bitnot_mixed",
        r#"<?php
class H {
    private int $logged = 0;
    public function setLoggers(array $loggers): void {
        foreach ($loggers as $type => $log) {
            if (null === $log) { $this->logged &= ~$type; } else { $this->logged |= $type; }
        }
    }
    public function get(): int { return $this->logged; }
}
$h = new H;
$h->setLoggers([4 => 'x', 8 => 'y']);
$h->setLoggers([4 => null]);
echo $h->get(), "\n";
"#,
    );
    assert_eq!(ours, php);
}

/// `$a[$k] = $b['x'][$k] = $closure`: the string-offset arm of the nested write casts the stored
/// value to a string, which for a statically known closure has no lowering ("string cast for PHP
/// type Callable") though only a string container ever reaches it (symfony/framework-bundle's
/// `TestContainer::set()`).
#[test]
fn no_interpreter_chained_nested_write_of_a_closure() {
    let (ours, php) = closed_vs_php(
        "cw_nested_closure_write",
        r#"<?php
class C { public array $factories = []; }
class TC {
    private array $nonShared = ['a' => true];
    function pub(): C { static $c; return $c ??= new C; }
    function set(string $id, mixed $service): void {
        $container = $this->pub();
        if (isset($this->nonShared[$id])) {
            if (!$service instanceof \Closure) { throw new Exception('bad'); }
            $container->factories[$id] = $container->factories['service_container'][$id] = $service;
        }
    }
    function n() { return count($this->pub()->factories); }
}
$t = new TC;
$t->set('a', fn() => 1);
echo $t->n(), "\n";
"#,
    );
    assert_eq!(ours, php);
}

/// A closure bound to a class that does not declare the static property it reads through `self`
/// (symfony/routing's `Router` closures, rebound at every scope a bind site can name). PHP raises
/// `Error: Access to undeclared static property Other::$cache` only when the access runs; the
/// backend refused the whole body ("load_static_property for missing static property").
#[test]
fn no_interpreter_closure_bound_to_a_class_without_the_static_property_throws_like_php() {
    let source = r#"<?php
class R {
    private static ?array $cache = ['x' => 1, 'y' => 2];
    public $tag = 't';
    public function f() {
        return function ($p) {
            unset(self::$cache[$p]);
            return $this->tag . count(self::$cache);
        };
    }
}
class Other { public $tag = 'o'; }
$c = (new R)->f();
echo $c('x'), "\n";
$b = Closure::bind($c, new Other, Other::class);
try { echo $b('y'), "\n"; } catch (Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
echo $c('y'), "\n";
"#;
    let dir = make_test_dir("cw_closure_scope_static");
    fs::write(dir.join("main.php"), source).unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
}

/// `unset($this->prop[$key])` inside a closure. A closure's `$this` can be rebound by
/// `Closure::bind()`, so it is a runtime-shaped (boxed) receiver rather than an object of the
/// lexical class; the declared-array unset fetched the property for write through that boxed
/// receiver, which the backend refused ("prop_get_for_write for receiver PHP type Mixed") and
/// which kept symfony/cache's `ContractsTrait::doGet()` closure out of a build without the interpreter.
#[test]
fn no_interpreter_unset_property_element_in_a_closure_matches_php() {
    let source = r#"<?php
trait Computing {
    private array $computing = [];
    private function run(callable $cb) { $save = true; return $cb(new stdClass, $save); }
    public function doGet(string $key, callable $callback) {
        return $this->run(function ($item, bool &$save) use ($callback, $key) {
            if (isset($this->computing[$key])) { return 0; }
            $this->computing[$key] = $key;
            $this->computing['other'] = 'x';
            try {
                return $callback($item, $save) . count($this->computing);
            } finally {
                unset($this->computing[$key]);
            }
        });
    }
    public function left() { return implode(',', array_keys($this->computing)); }
}
class A { use Computing; }
class B { use Computing; }
$a = new A;
echo $a->doGet("k", fn($i, $s) => 5), " ", $a->left(), "\n";
$b = new B;
echo $b->doGet("z", fn($i, $s) => 6), " ", $b->left(), "\n";
"#;
    // Heap-checked: the by-ref closure parameter's refcount defect this test was once written
    // around is gone, and symfony/cache runs this shape on every `doGet()` of a `--web` worker.
    let (stdout, heap, dir) = closed_run("cw_unset_closure", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert_eq!(heap, "HEAP DEBUG: leak summary: clean");
}

/// A date/time method called on a receiver whose class is only known at run time dispatches
/// through the source vtable, so its body must be lowered even though no call site names a
/// date/time class. Symfony's `AboutCommand::isExpired()` re-assigns a string parameter from
/// `DateTimeImmutable::createFromFormat()` and calls `->modify()` on it: the no-interpreter console
/// jumped to a null vtable slot (SIGSEGV). An eval bridge masks the defect, because it lowers the
/// whole alias surface, so this must be a `@never-link-interpreter` build.
#[test]
fn no_interpreter_date_method_on_a_runtime_typed_receiver_is_lowered() {
    let source = r#"<?php
function parse(string $date): mixed {
    return \DateTimeImmutable::createFromFormat('d/m/Y', '01/' . $date);
}
function shift(string $date): string {
    $date = \DateTimeImmutable::createFromFormat('d/m/Y', '01/' . $date);
    return false !== $date ? $date->modify('last day of this month 23:59:59')->format('Y-m-d H:i:s') : 'bad';
}
$d = parse($argc > 5 ? '13/2026' : '02/2024');
echo get_class($d), "\n";
echo $d->modify('last day of this month 23:59:59')->format('Y-m-d H:i:s'), "\n";
echo $d->setDate(2020, 5, 17)->format('Y-m-d'), "\n";
echo shift($argc > 5 ? '13/2026' : '12/2026'), "\n";
"#;
    let dir = make_test_dir("cw_date_dynamic_receiver");
    fs::write(dir.join("main.php"), source).unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    let output = run(&dir);
    assert!(output.status.success(), "run failed: {:?}", output.status);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
}

/// A first-class callable of a static method on a class a build without the interpreter never has
/// (`\GuzzleHttp\UriTemplate\UriTemplate::expand(...)` behind `class_exists()`, symfony/http-client's
/// `UriTemplateHttpClient`) compiles: the guarded branch is never taken, and an unguarded one
/// raises php's `Error: Class "X" not found`. It was `Undefined class`, which handed the class
/// file to the runtime and failed the build without the interpreter.
#[test]
fn no_interpreter_static_callable_of_an_absent_class_raises_at_run_time() {
    let dir = make_test_dir("cw_absent_fcc");
    fs::write(dir.join("main.php"), r#"<?php
final class Expander {
    private function create(): \Closure
    {
        if (class_exists(\GuzzleHttp\UriTemplate\UriTemplate::class)) {
            return \GuzzleHttp\UriTemplate\UriTemplate::expand(...);
        }
        if (class_exists(\League\Uri\UriTemplate::class)) {
            return static fn (string $url, array $vars): string => (new \League\Uri\UriTemplate($url))->expand($vars);
        }
        if (class_exists(\Rize\UriTemplate::class)) {
            return (new \Rize\UriTemplate())->expand(...);
        }
        return static fn (string $url, array $vars): string => strtr($url, $vars);
    }
    public function run(): string { return ($this->create())('/{a}', ['{a}' => 'x']); }
}
echo (new Expander())->run(), "\n";
try { $f = \Missing\Tool::make(...); } catch (\Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
"#).unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    assert_eq!(text(&run(&dir).stdout), "/x\nError: Class \"Missing\\Tool\" not found\n");
}

/// A method returning a constant of a class nothing declares, the shape of Symfony's
/// `EqualToValidator::getErrorCode()` over an `EqualTo` the program never loads: it compiles (the
/// backend used to refuse the whole file) and raises php's catchable `Class "X" not found`.
#[test]
fn no_interpreter_constant_of_an_absent_class_is_class_not_found() {
    let source = r#"<?php
class Validator {
    protected function getErrorCode(): ?string { return \Missing\EqualTo::NOT_EQUAL_ERROR; }
    public function code(): ?string { return $this->getErrorCode(); }
}
echo "start\n";
try { var_dump((new Validator)->code()); } catch (\Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
"#;
    let (stdout, _, dir) = closed_run("cw_absent_constant", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert_eq!(stdout, "start\nError: Class \"Missing\\EqualTo\" not found\n");
}

/// A string that names one of elephc's buffer builtins (`'buffer_free'`, a key of the opcache
/// status array) declares no callable wrapper for it: the wrapper failed the checker
/// ("buffer_free() argument must be buffer<T>") and stopped the build. Output from php.
#[test]
fn no_interpreter_buffer_builtin_name_in_a_string_compiles() {
    let source = "<?php\n$a = ['buffer_free' => 1, 'buffer_len' => 2];\necho implode(',', array_keys($a)), ':', array_sum($a), \"\\n\";\n";
    let (stdout, _, dir) = closed_run("cw_buffer_name", source);
    assert_eq!(stdout, "buffer_free,buffer_len:3\n");
    assert_eq!(stdout, php_stdout(&dir));
}

/// A no-interpreter `require` of a path nothing compiled answers raises php's catchable `Error`
/// after the stream warning: `catch` and `finally` run and the program goes on. The include
/// routine used to write a fatal line and `exit(255)`, so no handler ever saw it. php's
/// installation-dependent ` (include_path='…')` suffix is the one normalization.
#[test]
fn no_interpreter_failed_require_throws_a_catchable_error() {
    let source = "<?php\n$p = __DIR__ . '/missing-' . $argc . '.php';\ntry { require $p; }\ncatch (\\Error $e) { echo 'fallback: ', get_class($e), ': ', str_replace(__DIR__, 'DIR', $e->getMessage()), \"\\n\"; }\nfinally { echo \"finally\\n\"; }\necho \"after\\n\";\n";
    let (stdout, heap, dir) = closed_run_with("cw_require_catch", source, &["--ini", "display_errors=stderr"]);
    assert_eq!(stdout, without_include_path(&php_stdout(&dir)));
    assert_eq!(stdout, "fallback: Error: Failed opening required 'DIR/missing-1.php'\nfinally\nafter\n");
    assert!(heap.contains("leak summary: clean"), "{heap}");
}

/// A Reflection method named only at run time still has a body in a strict build without the interpreter.
#[test]
fn no_interpreter_runtime_named_reflection_method_has_a_body() {
    let dir = make_test_dir("cw_reflection_dynamic");
    fs::write(
        dir.join("main.php"),
        r#"<?php
namespace App\Models;
class Foo {}
$r = new \ReflectionClass(Foo::class);
$m = $argc > 5 ? 'getName' : 'getShortName';
echo $r->$m(), "\n";
"#,
    )
    .unwrap();
    compile_ok(&dir, &["@never-link-interpreter"]);
    assert_eq!(text(&run(&dir).stdout), "Foo\n");
}

/// By-reference write-back through run-time callables (elements, properties, static properties,
/// named and variadic arguments) prints what php prints with a clean heap, in the strict closed
/// world (no interpreter linked) and with the interpreter linked (`--with-eval`).
#[test]
fn by_ref_write_back_through_callables_matches_php_closed_and_with_the_interpreter() {
    let dir = make_test_dir("cw_write_back");
    fs::write(dir.join("main.php"), include_str!("fixtures/by_ref_write_back_through_callables.php")).unwrap();
    let expected = php_stdout(&dir);
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug", "--ini", "display_errors=stderr"]);
    let closed = run(&dir);
    assert_eq!(text(&closed.stdout), expected, "build without the interpreter");
    assert!(text(&closed.stderr).contains("leak summary: clean"), "{}", text(&closed.stderr));
    assert!(!links_interpreter(&dir), "the by-reference query is answered from the descriptor");
    compile_ok(&dir, &["--with-eval", "--heap-debug", "--ini", "display_errors=stderr"]);
    let linked = run(&dir);
    assert!(links_interpreter(&dir));
    assert_eq!(text(&linked.stdout), expected, "interpreter linked");
    assert!(text(&linked.stderr).contains("leak summary: clean"), "{}", text(&linked.stderr));
}

/// Runs the elephc CLI in `dir` with the user's real cache (the managed libxml2 package lives
/// there), in the strict build without the interpreter; returns the compiler's output.
fn elephc_strict_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(elephc_bin()).arg("build")
        .env("ELEPHC_NEVER_LINK_INTERPRETER", "1")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("failed to spawn elephc")
}

/// Declares the managed libxml2 native package in `dir` and installs its lock for the host;
/// `false` means the host has no such package cached (the test then skips).
fn install_xml_native(dir: &Path) -> bool {
    let target = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "macos-aarch64",
        ("linux", "x86_64") => "linux-x86_64",
        ("linux", "aarch64") => "linux-aarch64",
        _ => return false,
    };
    fs::write(dir.join("elephc.toml"), "[native]\nschema = 1\n\n[native.dependencies]\nlibxml2 = \"2.15.3\"\n").unwrap();
    elephc_strict_in(dir, &["native", "install", "--target", target]).status.success()
}

/// The Symfony Demo's passing-mode query shapes and the loop/element matrix compile with the real
/// CLI in the strict build without the interpreter, with SimpleXMLElement in the program: no interpreter is linked
/// and the output is what php prints, with a clean heap.
#[test]
fn no_interpreter_strict_cli_compiles_passing_mode_query_shapes_with_simplexml() {
    for (prefix, source) in [
        ("cw_strict_demo", include_str!("fixtures/no_interpreter_by_ref_demo_shapes.php")),
        ("cw_strict_loops", include_str!("fixtures/descriptor_element_arguments_in_loops.php")),
    ] {
        let dir = make_test_dir(prefix);
        fs::write(dir.join("main.php"), source).unwrap();
        if !install_xml_native(&dir) {
            eprintln!("skipping {prefix}: managed native libxml2 is not installed for this host");
            continue;
        }
        let compiled = elephc_strict_in(&dir, &["--heap-debug", "--php-version", "8.5", "main.php"]);
        assert!(compiled.status.success(), "{prefix}: {}{}", text(&compiled.stdout), text(&compiled.stderr));
        let output = run(&dir);
        assert_eq!(text(&output.stdout), php_stdout(&dir), "{prefix}");
        assert!(text(&output.stderr).contains("leak summary: clean"), "{prefix}: {}", text(&output.stderr));
        assert!(!links_interpreter(&dir), "{prefix}: the by-reference query is answered from the descriptor");
    }
}

/// Composer's `autoload.files` shape: `autoload_real.php` binds a closure and `require`s every
/// `ComposerStaticInit::$files` entry through a computed path. The entry is a guarded function
/// declaration (`symfony/deprecation-contracts/function.php`). In a build without the interpreter the file is
/// carried by the compiler, so the run-time `require` of it must behave like php's (the function
/// declared exactly once), not fatal because its top level "cannot be run from an include".
fn composer_files_fixture(prefix: &str, main: &str) -> PathBuf {
    let dir = make_test_dir(prefix);
    fs::create_dir_all(dir.join("vendor/composer")).unwrap();
    fs::create_dir_all(dir.join("vendor/sym/contracts")).unwrap();
    fs::write(
        dir.join("composer.json"),
        r#"{"autoload":{"files":["vendor/sym/contracts/function.php"]}}"#,
    )
    .unwrap();
    fs::write(
        dir.join("vendor/sym/contracts/function.php"),
        "<?php\nif (!function_exists('cw_trigger')) {\n    function cw_trigger(string $package, string $message): string { return $package . ':' . $message; }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/composer/autoload_static.php"),
        "<?php\nnamespace Composer\\Autoload;\nclass ComposerStaticInitCw\n{\n    public static $files = array (\n        'abc123' => __DIR__ . '/..' . '/sym/contracts/function.php',\n    );\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/composer/autoload_real.php"),
        "<?php\nclass ComposerAutoloaderInitCw\n{\n    public static function getLoader()\n    {\n        require __DIR__ . '/autoload_static.php';\n        $filesToLoad = \\Composer\\Autoload\\ComposerStaticInitCw::$files;\n        $requireFile = \\Closure::bind(static function ($fileIdentifier, $file) {\n            if (empty($GLOBALS['__composer_autoload_files'][$fileIdentifier])) {\n                $GLOBALS['__composer_autoload_files'][$fileIdentifier] = true;\n\n                require $file;\n            }\n        }, null, null);\n        foreach ($filesToLoad as $fileIdentifier => $file) {\n            $requireFile($fileIdentifier, $file);\n        }\n    }\n}\n",
    )
    .unwrap();
    fs::write(dir.join("main.php"), main).unwrap();
    dir
}

/// Compiles the fixture strictly closed and compares its stdout with php's.
fn assert_composer_files_like_php(prefix: &str, main: &str) {
    let dir = composer_files_fixture(prefix, main);
    compile_ok(&dir, &["@never-link-interpreter"]);
    let ours = run(&dir);
    assert_eq!(text(&ours.stdout), php_stdout(&dir), "{}", text(&ours.stderr));
    assert!(ours.status.success(), "{}", text(&ours.stderr));
}

#[test]
fn no_interpreter_composer_files_entry_runs_its_guarded_function_once() {
    assert_composer_files_like_php(
        "cw_composer_files",
        "<?php\nrequire __DIR__ . '/vendor/composer/autoload_real.php';\nComposerAutoloaderInitCw::getLoader();\necho cw_trigger('pkg', 'msg'), \"\\n\";\n",
    );
}

#[test]
fn no_interpreter_composer_files_entry_survives_a_second_require_and_require_once() {
    assert_composer_files_like_php(
        "cw_composer_files_again",
        "<?php\nrequire __DIR__ . '/vendor/composer/autoload_real.php';\nComposerAutoloaderInitCw::getLoader();\n$file = __DIR__ . '/vendor/sym/contracts/function.php';\nrequire $file;\nvar_dump(require_once $file);\nvar_dump(require $file);\necho cw_trigger('pkg', 'again'), \"\\n\";\n",
    );
}

/// The program the eval tests below share: a computed string evaluated at run time. php prints 42.
const COMPUTED_EVAL_MAIN: &str =
    "<?php\necho eval('return ' . ($argc > 5 ? '0' : '6 * 7') . ';'), \"\\n\";\n";

/// Asserts that a build refused because of an `eval()` it cannot compile: the failure goes to
/// stdout, names the eval's `site` (file:line), carries the hint, and leaves no binary.
fn assert_refused_with_eval_hint(dir: &Path, output: &Output, site: &str) {
    assert!(!output.status.success(), "an eval the build cannot compile must fail it");
    assert!(!dir.join("main").exists(), "no binary may be left behind");
    let stdout = text(&output.stdout);
    assert!(stdout.contains("error: the program still needs the interpreter"), "{stdout}");
    assert!(stdout.contains(site), "the reason must name {site}:\n{stdout}");
    assert!(
        stdout.contains("rebuild with --with-eval, or enable eval in elephc.toml"),
        "the hint must name both ways to ask for the interpreter:\n{stdout}"
    );
}

/// A computed `eval()` in the program fails a default build with its site and the hint, never
/// links the interpreter on its own.
#[test]
fn default_build_with_a_computed_eval_fails_with_the_hint() {
    let dir = make_test_dir("cw_computed_eval_default");
    fs::write(dir.join("main.php"), COMPUTED_EVAL_MAIN).unwrap();
    let output = compile(&dir, &[]);
    assert_refused_with_eval_hint(&dir, &output, "main.php:2");
}

/// `--with-eval` links the interpreter from the start of the same build: the computed eval runs
/// and prints what php does (`php -n` prints 42).
#[test]
fn with_eval_flag_runs_a_computed_eval() {
    let dir = make_test_dir("cw_computed_eval_flag");
    fs::write(dir.join("main.php"), COMPUTED_EVAL_MAIN).unwrap();
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), "42\n");
    assert!(links_interpreter(&dir), "--with-eval links the interpreter");
}

/// `[build] with = ["eval"]` in `elephc.toml` asks for the interpreter as `--with-eval` does.
#[test]
fn elephc_toml_build_with_eval_runs_a_computed_eval() {
    let dir = make_test_dir("cw_computed_eval_toml");
    fs::write(dir.join("main.php"), COMPUTED_EVAL_MAIN).unwrap();
    fs::write(dir.join("elephc.toml"), "[build]\nwith = [\"eval\"]\n").unwrap();
    compile_ok(&dir, &[]);
    assert_eq!(text(&run(&dir).stdout), "42\n");
    assert!(links_interpreter(&dir), "the toml option links the interpreter");
}

/// A name `[build] with` does not know fails the build like an unknown `--with-<name>`.
#[test]
fn elephc_toml_build_with_unknown_name_fails_the_build() {
    let dir = make_test_dir("cw_toml_unknown_with");
    fs::write(dir.join("main.php"), "<?php\necho 1;\n").unwrap();
    fs::write(dir.join("elephc.toml"), "[build]\nwith = [\"nonesuch\"]\n").unwrap();
    let output = compile(&dir, &[]);
    assert!(!output.status.success());
    assert!(text(&output.stderr).contains("unknown capability `nonesuch`"), "{}", text(&output.stderr));
}

/// A computed eval in a dependency (a `vendor` directory) fails a default build exactly as one in
/// the project does, and runs with the flag (`php -n` prints 42).
#[test]
fn dependencys_computed_eval_needs_the_flag() {
    let dir = make_test_dir("cw_vendor_computed_eval");
    fs::create_dir_all(dir.join("vendor/acme/gen")).unwrap();
    fs::write(
        dir.join("vendor/acme/gen/Gen.php"),
        "<?php\nfunction run_expr(string $e) { return eval('return ' . $e . ';'); }\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/acme/gen/Gen.php';\necho run_expr($argc > 5 ? '0' : '6 * 7'), \"\\n\";\n",
    )
    .unwrap();
    let refused = compile(&dir, &[]);
    assert_refused_with_eval_hint(&dir, &refused, "vendor/acme/gen/Gen.php:2");
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), "42\n");
    assert!(links_interpreter(&dir));
}

/// A literal `eval()` that declares a class is compiled natively: a default build links no
/// interpreter and prints what `php -n` prints (hi), and so does a `--with-eval` build.
#[test]
fn literal_eval_declaring_a_class_is_compiled_without_the_interpreter() {
    let dir = make_test_dir("cw_project_literal_eval");
    fs::write(
        dir.join("main.php"),
        "<?php\neval('class Evald { public function hi(): string { return \"hi\"; } }');\necho (new Evald())->hi(), \"\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &[]);
    assert_eq!(text(&run(&dir).stdout), "hi\n");
    assert!(!links_interpreter(&dir));
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), "hi\n");
}

/// The same literal eval inside a dependency is compiled natively too.
#[test]
fn dependencys_literal_eval_declaring_a_class_is_compiled_without_the_interpreter() {
    let dir = make_test_dir("cw_vendor_literal_eval");
    fs::create_dir_all(dir.join("vendor/acme/gen")).unwrap();
    fs::write(
        dir.join("vendor/acme/gen/Gen.php"),
        "<?php\nfunction make_evald() { eval('class Evald { public function hi(): string { return \"hi\"; } }'); return new Evald(); }\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/acme/gen/Gen.php';\necho make_evald()->hi(), \"\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &[]);
    assert_eq!(text(&run(&dir).stdout), "hi\n");
    assert!(!links_interpreter(&dir));
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), "hi\n");
}

/// A literal `eval()` that cannot be moved ahead of its call, whose callee is declared
/// conditionally, still needs the interpreter: the default build fails with the reason and the
/// hint, and `--with-eval` runs it (`php -n` prints 11).
#[test]
fn literal_eval_that_cannot_be_compiled_needs_the_flag() {
    let dir = make_test_dir("cw_uncompilable_literal_eval");
    fs::write(
        dir.join("main.php"),
        "<?php\nif ($argc > 0) { function f($a, $b) { echo $a, $b, \"\\n\"; } }\nf($argc, eval('$argc = 5; return 1;'));\n",
    )
    .unwrap();
    let refused = compile(&dir, &[]);
    assert_refused_with_eval_hint(&dir, &refused, "function that owns an eval context");
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), "11\n");
    assert!(links_interpreter(&dir));
}

/// The project's own class file reached only through the autoloader evaluates a computed string:
/// a default build names the file and line, and `--with-eval` runs it (`php -n` prints 42).
#[test]
fn projects_autoloaded_class_with_a_computed_eval_needs_the_flag() {
    let dir = make_test_dir("cw_autoloaded_computed_eval");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("src/Calc.php"),
        "<?php\nnamespace App;\nfinal class Calc {\n    public static function run(string $expr): mixed { return eval('return ' . $expr . ';'); }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/autoload.php';\necho \\App\\Calc::run($argc > 5 ? '0' : '6 * 7'), \"\\n\";\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join("vendor")).unwrap();
    fs::write(dir.join("vendor/autoload.php"), "<?php\n").unwrap();
    let refused = compile(&dir, &[]);
    assert_refused_with_eval_hint(&dir, &refused, "src/Calc.php:4");
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), "42\n");
    assert!(links_interpreter(&dir));
}

/// An include whose path the condition binds, and one computed from a variable, with no eval in
/// the program: the build answers both from the compiled sources and links no interpreter. The
/// output is php's (`php -n` prints maint, data, end).
#[test]
fn computed_include_without_eval_builds_without_the_interpreter() {
    let dir = make_test_dir("cw_computed_include_no_eval");
    // The path's literal parts bound it to inc/*.php: the build compiles those files as include
    // units and answers the include from them.
    fs::create_dir_all(dir.join("inc")).unwrap();
    fs::write(dir.join("maint.php"), "<?php\necho \"maint\\n\";\n").unwrap();
    fs::write(dir.join("inc/a.php"), "<?php\necho \"a\\n\";\n").unwrap();
    fs::write(dir.join("inc/b.php"), "<?php\necho \"b\\n\";\n").unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nif (file_exists($m = __DIR__ . '/maint.php')) {\n    require $m;\n}\n$n = $argc > 5 ? 'b' : 'a';\nrequire __DIR__ . '/inc/' . $n . '.php';\necho \"end\\n\";\n",
    )
    .unwrap();
    let expected = php_stdout(&dir);
    assert_eq!(expected, "maint\na\nend\n");
    compile_ok(&dir, &[]);
    assert!(!links_interpreter(&dir), "a bounded include is no reason to link the interpreter");
    assert_eq!(text(&run(&dir).stdout), expected);
    // `--with-eval` runs the include in the interpreter: same output.
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), expected);
    assert!(links_interpreter(&dir));
}

/// A bounded include that can reach a file the build cannot compile as an include unit (one that
/// declares a function) fails the build, naming the site and the file, and runs with `--with-eval`.
#[test]
fn bounded_computed_include_reaching_an_uncompilable_file_fails_with_the_hint() {
    let dir = make_test_dir("cw_computed_include_uncompilable");
    fs::create_dir_all(dir.join("inc")).unwrap();
    fs::write(dir.join("inc/a.php"), "<?php\necho \"a\\n\";\n").unwrap();
    fs::write(dir.join("inc/b.php"), "<?php\nfunction from_b() { return \"b\"; }\necho from_b(), \"\\n\";\n").unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\n$n = $argc > 5 ? 'b' : 'a';\nrequire __DIR__ . '/inc/' . $n . '.php';\n",
    )
    .unwrap();
    let refused = compile(&dir, &[]);
    assert_refused_with_eval_hint(&dir, &refused, "main.php:3");
    assert!(text(&refused.stdout).contains("inc/b.php"), "{}", text(&refused.stdout));
    compile_ok(&dir, &["--with-eval"]);
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// A computed eval at the same kind of site (behind the file_exists guard, next to a computed
/// include) fails the build with the hint instead of linking the interpreter.
#[test]
fn computed_eval_next_to_a_computed_include_fails_with_the_hint() {
    let dir = make_test_dir("cw_computed_eval_with_include");
    fs::write(dir.join("maint.php"), "<?php\necho \"maint\\n\";\n").unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nif (file_exists($m = __DIR__ . '/maint.php')) {\n    require $m;\n    eval('echo ' . ($argc > 5 ? '1' : '2') . ';');\n}\n",
    )
    .unwrap();
    let refused = compile(&dir, &[]);
    assert_refused_with_eval_hint(&dir, &refused, "main.php:4");
}

/// A fully static literal `eval()` assigned into an array element inside a method with locals
/// owns no eval context: the build links no interpreter, and the output is php's.
#[test]
fn static_literal_eval_in_a_method_with_locals_links_no_interpreter() {
    let dir = make_test_dir("cw_static_eval_in_method");
    fs::write(
        dir.join("main.php"),
        "<?php\nclass Adapter {\n    private array $files = [];\n    private function getFile(string $id): string { return \"/d/$id\"; }\n    public function fetch(array $ids): array {\n        $values = [];\n        foreach ($ids as $id) {\n            $values[$id] = eval('return 1;');\n            $values[$id] .= $this->files[$id] ??= $this->getFile($id);\n        }\n        return $values;\n    }\n}\necho json_encode((new Adapter)->fetch(['a', 'b'])), \"\\n\";\n",
    )
    .unwrap();
    compile_ok(&dir, &[]);
    assert_eq!(text(&run(&dir).stdout), "{\"a\":\"1\\/d\\/a\",\"b\":\"1\\/d\\/b\"}\n");
    assert!(!links_interpreter(&dir), "a fully static literal eval must not link the interpreter");
}

/// A file written at run time with the bytes of a compiled unit, in a directory the build never
/// saw, runs that unit: same value, its own `_once` identity, as php answers it. A file with other
/// content throws an `Error` asking for a rebuild (elephc only: php would parse it).
#[test]
fn no_interpreter_include_of_a_rewritten_cache_file_runs_the_unit_with_the_same_bytes() {
    let dir = make_test_dir("include_twins");
    fs::create_dir_all(dir.join("cache")).unwrap();
    fs::write(dir.join("cache/routes.php"), "<?php\nreturn ['home' => '/', 'n' => 3];\n").unwrap();
    fs::write(dir.join("cache/other.php"), "<?php\nreturn 'other';\n").unwrap();
    fs::write(
        dir.join("cache/preload.php"),
        "<?php\nopcache_compile_file(__DIR__ . '/routes.php');\nopcache_compile_file(__DIR__ . '/other.php');\n",
    )
    .unwrap();
    // The includes of computed paths sit in a dependency, as a framework's do.
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::write(
        dir.join("vendor/acme/Loader.php"),
        r#"<?php
function probe(string $base, string $out, string $name): void {
    file_put_contents($out . '/' . $name, file_get_contents($base . '/cache/' . $name));
    var_dump(require $out . '/' . $name);
    var_dump(include_once $out . '/' . $name);
    var_dump(include $out . '/' . $name);
}
function run(string $base, int $run): void {
    // A program that reads frames records their arguments, in the twin too.
    debug_backtrace();
    $out = $base . '/fresh' . $run;
    @mkdir($out);
    probe($base, $out, 'routes.php');
    probe($base, $out, 'other.php');
    var_dump(require_once $out . '/../fresh' . $run . '/routes.php');
    file_put_contents($out . '/routes.php', "<?php\nreturn 'changed';\n");
    try {
        var_dump(require $out . '/routes.php');
    } catch (Error $e) {
        echo str_replace($base, 'DIR', $e->getMessage()), "\n";
    }
    var_dump(@include $out . '/missing.php');
    file_put_contents($out . '/code.php', "<?php\nreturn PHP_VERSION;\n");
    try {
        require $out . '/code.php';
    } catch (Error $e) {
        if (!str_contains($e->getMessage(), 'its content is not one this build compiled')) echo $e->getMessage();
    }
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/acme/Loader.php';\nrun(__DIR__, $argc);\n",
    )
    .unwrap();
    let preload = format!("opcache.preload={}", dir.join("cache/preload.php").display());
    compile_ok(&dir, &["--ini", "opcache.enable_cli=1", "--ini", &preload]);
    assert!(!links_interpreter(&dir), "matching by content links no interpreter");
    let ours = run(&dir);
    let php = Command::new("php")
        .args(["-n", "-d", "display_errors=stderr"])
        .arg(dir.join("main.php"))
        .current_dir(&dir)
        .output()
        .expect("php must be installed to pin the reference behaviour");
    // The rewritten literal is read as php reads it; rewritten code (below) is refused.
    let theirs = text(&php.stdout);
    assert_eq!(text(&ours.stdout), theirs, "{}", text(&ours.stderr));
}

/// A cache entry written again with other scalar values, in another directory, runs the variant of
/// the compiled file with the values and the location of the file that was included
/// (Symfony's `cache:clear` dumps its container again with another build id and time).
/// Anything else changed -- a statement, a key, a condition, an include path, a class name, the
/// body of a method -- is refused by name.
#[test]
fn no_interpreter_include_of_a_dumped_again_file_reads_its_new_values() {
    let dir = make_test_dir("include_templates");
    fs::create_dir_all(dir.join("cache")).unwrap();
    let entry = r#"<?php
if (class_exists('Nothing\\Missing', false)) {
} elseif (!include __DIR__.'/sub.php') {
    return;
}
return new ArrayObject([
    'build.id' => 'a1b2',
    'build.time' => 1700000000,
    'ratio' => 1.5,
    'debug' => false,
    'none' => null,
    'mode' => \PHP_SAPI === 'cli' ? 'web=0' : 'web=1',
    'parts' => ['dir' => __DIR__, 'file' => basename(__FILE__), 'negative' => -5],
]);
"#;
    fs::write(dir.join("cache/entry.php"), entry).unwrap();
    fs::write(dir.join("cache/sub.php"), "<?php\nreturn 'sub';\n").unwrap();
    fs::write(
        dir.join("cache/Dumped.php"),
        "<?php\nfinal class Dumped {\n    public function id(): string { return __DIR__ . 'a1'; }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("cache/preload.php"),
        "<?php\nopcache_compile_file(__DIR__ . '/entry.php');\nopcache_compile_file(__DIR__ . '/sub.php');\nrequire_once __DIR__ . '/Dumped.php';\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::write(
        dir.join("vendor/acme/Loader.php"),
        r#"<?php
function show(string $base, mixed $value): void {
    // `serialize()` is exact in both, NUL bytes included.
    echo str_replace($base, 'DIR', serialize($value->getArrayCopy())), "\n";
}
function dump(string $base, string $out, array $changes): string {
    @mkdir($out);
    copy($base . '/cache/sub.php', $out . '/sub.php');
    $source = file_get_contents($base . '/cache/entry.php');
    foreach ($changes as $from => $to) {
        $source = str_replace($from, $to, $source);
    }
    file_put_contents($out . '/entry.php', $source);
    return $out . '/entry.php';
}
function refused(string $base, string $path): void {
    try {
        require $path;
        echo "included\n";
    } catch (Error $e) {
        echo str_replace($base, 'DIR', $e->getMessage()), "\n";
    }
}
function run(string $base, int $run): void {
    $values = [
        "'a1b2'" => '"c3\t\0d4"', '1700000000' => '1800000007', '1.5' => '2.5',
        "'debug' => false" => "'debug' => true", "'none' => null" => "'none' => 'some'",
        "'web=0'" => "'it\\'s'", '-5' => '-6',
    ];
    $first = dump($base, $base . '/fresh' . $run, $values);
    show($base, require $first);
    show($base, include $first);
    var_dump(include_once $first);
    show($base, require dump($base, $base . '/renamed' . $run, ['1700000000' => '1900000000']));
    echo "---\n";
    $i = 0;
    foreach ([
        ["return new ArrayObject([" => "echo 'added';\nreturn new ArrayObject(["],
        ["'build.id'" => "'build.ID'"],
        ["'Nothing\\\\Missing'" => "'Nothing\\\\Other'"],
        ["'/sub.php'" => "'/other.php'"],
        ["new ArrayObject(" => "new ArrayIterator("],
        ["1700000000" => "time()"],
        ["1700000000" => " 1700000000"],
        ["]);\n" => "]);\necho 'after';\n"],
        ["]);\n" => "]"],
    ] as $change) {
        refused($base, dump($base, $base . '/refused' . $run . '_' . $i++, $change));
    }
    @mkdir($base . '/method' . $run);
    $class = str_replace("'a1'", "'b2'", file_get_contents($base . '/cache/Dumped.php'));
    file_put_contents($base . '/method' . $run . '/Dumped.php', $class);
    refused($base, $base . '/method' . $run . '/Dumped.php');
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/acme/Loader.php';\nrun(__DIR__, $argc);\n",
    )
    .unwrap();
    let preload = format!("opcache.preload={}", dir.join("cache/preload.php").display());
    fs::write(dir.join("elephc.toml"), "[build]\ninclude = [\"cache\"]\n").unwrap();
    compile_ok(&dir, &["--ini", "opcache.enable_cli=1", "--ini", &preload]);
    assert!(!links_interpreter(&dir), "matching a template links no interpreter");
    let ours = run(&dir);
    for entry in fs::read_dir(&dir).unwrap() {
        let name = entry.unwrap().file_name();
        let name = name.to_string_lossy();
        if name.starts_with("fresh") || name.starts_with("renamed") || name.starts_with("refused") {
            fs::remove_dir_all(dir.join(&*name)).unwrap();
        }
    }
    let php = Command::new("php")
        .args(["-n", "-d", "display_errors=stderr"])
        .arg(dir.join("main.php"))
        .current_dir(&dir)
        .output()
        .expect("php must be installed to pin the reference behaviour");
    let ours = text(&ours.stdout);
    let (accepted, refusals) = ours.split_once("---\n").unwrap_or_else(|| panic!("{ours}"));
    let theirs = text(&php.stdout);
    assert_eq!(Some(accepted), theirs.split_once("---\n").map(|(before, _)| before));
    let message = |path: &str| {
        format!("Cannot include 'DIR/{path}': its content is not one this build compiled; rebuild the application\n")
    };
    let expected: String = (0..9)
        .map(|index| message(&format!("refused1_{index}/entry.php")))
        .chain([message("method1/Dumped.php")])
        .collect();
    assert_eq!(refusals, expected);
}

/// A declaring file under `[build] include` that the program writes into another directory runs
/// its compiled class there, and `__DIR__` / `__FILE__` in its methods, closures and parameter
/// defaults name the file that was included. A class already declared keeps its location, a
/// file that fixes `__DIR__` in a constant answers its own path only, and a `[build] include`-less
/// file gets no copy.
#[test]
fn no_interpreter_declaring_file_written_elsewhere_reads_its_new_location() {
    let dir = make_test_dir("include_relocation");
    fs::create_dir_all(dir.join("cache/prod")).unwrap();
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::write(
        dir.join("cache/prod/Factory.php"),
        r#"<?php
namespace Gen;
final class Factory {
    public function __construct(public string $base = __DIR__) {}
    public function dir(): string { return __DIR__; }
    public function file(): \Closure { return function (): string { return __FILE__; }; }
    public static function up(): string { return \dirname(__DIR__, 2) . '/x'; }
}
"#,
    )
    .unwrap();
    // Each fixes `__DIR__` where php evaluates it with the declaration: these keep their constants.
    for (name, body) in [
        ("Kept", "public const DIR = __DIR__;"),
        ("Prop", "public string $dir = __DIR__;"),
        ("Stat", "public function f(): string { static $d = __DIR__; return $d; }"),
        ("AnonProp", "public function f(): object { return new class { public string $d = __DIR__; }; }"),
        ("AnonConst", "public function f(): object { return new class { public const D = __DIR__; }; }"),
        ("AnonStatic", "public function f(): object { return new class { public static string $d = __DIR__; }; }"),
        ("Attr", "public function f(): \\Closure { return #[Marked(__DIR__)] static fn (): int => 1; }"),
    ] {
        fs::write(
            dir.join(format!("cache/prod/{name}.php")),
            format!("<?php\nfinal class {name} {{\n    {body}\n}}\n"),
        )
        .unwrap();
    }
    fs::write(
        dir.join("vendor/acme/Loader.php"),
        r#"<?php
function copied(string $base, string $name): string {
    @mkdir($base . '/cache/pro_');
    copy($base . '/cache/prod/' . $name, $base . '/cache/pro_/' . $name);
    return $base . '/cache/pro_/' . $name;
}
function run(string $base, int $mode): void {
    if ($mode > 1) {
        // The class is declared from its own path: the other copy redeclares it, as in php, and
        // the location stays.
        require $base . '/cache/prod/Factory.php';
        register_shutdown_function(function () use ($base) {
            echo "\n", str_replace($base, 'DIR', (new Gen\Factory())->dir()), "\n";
        });
        require copied($base, 'Factory.php');
        echo "not reached\n";
    }
    require copied($base, 'Factory.php');
    $factory = new Gen\Factory();
    foreach ([$factory->base, $factory->dir(), $factory->file()(), Gen\Factory::up()] as $value) {
        echo str_replace($base, 'DIR', $value), "\n";
    }
    // Declared now: the guard of a generated loader skips the other copy.
    class_exists('Gen\\Factory', false) || require $base . '/cache/prod/Factory.php';
    echo str_replace($base, 'DIR', (new Gen\Factory())->dir()), "\n";
    foreach (['Kept', 'Prop', 'Stat', 'AnonProp', 'AnonConst', 'AnonStatic', 'Attr'] as $name) {
        try {
            require copied($base, $name . '.php');
            echo "included $name\n";
        } catch (Error $e) {
            echo str_replace($base, 'DIR', $e->getMessage()), "\n";
        }
    }
}
"#,
    )
    .unwrap();
    fs::write(dir.join("main.php"), "<?php\nrequire __DIR__ . '/vendor/acme/Loader.php';\nrun(__DIR__, $argc);\n")
        .unwrap();
    fs::write(dir.join("elephc.toml"), "[build]\ninclude = [\"cache\"]\n").unwrap();
    compile_ok(&dir, &[]);
    assert!(!links_interpreter(&dir), "relocation links no interpreter");
    let refused: String = ["Kept", "Prop", "Stat", "AnonProp", "AnonConst", "AnonStatic", "Attr"]
        .iter()
        .map(|name| {
            format!(
                "Cannot include 'DIR/cache/pro_/{name}.php': its content is not one this build \
                 compiled; rebuild the application\n"
            )
        })
        .collect();
    assert_eq!(
        text(&run(&dir).stdout),
        format!("DIR/cache/pro_\nDIR/cache/pro_\nDIR/cache/pro_/Factory.php\nDIR/x\nDIR/cache/pro_\n{refused}")
    );
    fs::remove_dir_all(dir.join("cache/pro_")).unwrap();
    let redeclared = text(&Command::new(dir.join("main")).arg("again").output().unwrap().stdout);
    assert!(redeclared.contains("Cannot redeclare class Gen\\Factory"), "{redeclared}");
    assert!(redeclared.ends_with("\nDIR/cache/prod\n"), "{redeclared}");
}

/// A variant that throws strands nothing: the values it was handed are the dispatch function's
/// own locals, so thirty throwing includes leave as many live blocks as one.
#[test]
fn no_interpreter_variant_that_throws_releases_the_matched_values() {
    let dir = make_test_dir("include_templates_throw");
    fs::create_dir_all(dir.join("cache")).unwrap();
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::write(
        dir.join("cache/entry.php"),
        "<?php\nreturn new Boom(['id' => 'a1', 'dir' => __DIR__]);\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/acme/Loader.php"),
        r#"<?php
class Boom {
    public function __construct(array $values) { throw new RuntimeException($values['id']); }
}
function run(string $base, int $times): void {
    @mkdir($base . '/copy');
    $path = $base . '/copy/entry.php';
    file_put_contents($path, str_replace("'a1'", "'b2'", file_get_contents($base . '/cache/entry.php')));
    $last = '';
    for ($i = 0; $i < $times; $i++) {
        try {
            require $path;
        } catch (RuntimeException $e) {
            $last = $e->getMessage();
        }
    }
    echo $times, ' ', $last, "\n";
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/acme/Loader.php';\nrun(__DIR__, $argc > 1 ? 30 : 1);\n",
    )
    .unwrap();
    fs::write(dir.join("elephc.toml"), "[build]\ninclude = [\"cache\"]\n").unwrap();
    compile_ok(&dir, &["--heap-debug"]);
    let live = |args: &[&str]| {
        let output = Command::new(dir.join("main")).args(args).output().unwrap();
        let stderr = text(&output.stderr);
        let line = stderr.lines().find(|line| line.contains("live_blocks=")).unwrap_or_else(|| panic!("{stderr}"));
        let count = line.split("live_blocks=").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
        (text(&output.stdout), count)
    };
    let (once, live_once) = live(&[]);
    let (often, live_often) = live(&["many"]);
    assert_eq!((once.as_str(), often.as_str()), ("1 b2\n", "30 b2\n"));
    assert_eq!(live_often, live_once, "each thrown include must release what it was handed");
}

/// The bound location is a value of one request: after a request that ran the copy, the next one
/// that runs the compiled path names the compiled path again.
#[test]
fn no_interpreter_web_request_resets_the_location_of_a_relocated_file() {
    let dir = make_test_dir("include_relocation_web");
    fs::create_dir_all(dir.join("cache/prod")).unwrap();
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::write(
        dir.join("cache/prod/Factory.php"),
        "<?php\nfinal class Factory {\n    public function dir(): string { return __DIR__; }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/acme/Loader.php"),
        r#"<?php
function web(string $base): void {
    if (($_GET['from'] ?? '') === 'copy') {
        @mkdir($base . '/cache/pro_');
        copy($base . '/cache/prod/Factory.php', $base . '/cache/pro_/Factory.php');
        require $base . '/cache/pro_/Factory.php';
    } else {
        require $base . '/cache/prod/Factory.php';
    }
    echo basename((new Factory())->dir());
}
"#,
    )
    .unwrap();
    fs::write(dir.join("main.php"), "<?php\nrequire __DIR__ . '/vendor/acme/Loader.php';\nweb(__DIR__);\n")
        .unwrap();
    fs::write(dir.join("elephc.toml"), "[build]\ninclude = [\"cache\"]\n").unwrap();
    compile_ok(&dir, &["--web"]);
    let address = {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().to_string()
    };
    let mut server = Command::new(dir.join("main"))
        .args(["--listen", &address, "--workers", "1"])
        .spawn()
        .unwrap();
    let get = |from: &str| web_get(&address, &format!("/?from={from}"));
    let seen = [get("copy"), get("compiled"), get("copy"), get("compiled")];
    server.kill().unwrap();
    server.wait().unwrap();
    assert_eq!(seen.map(|body| body.contains("pro_")), [true, false, true, false]);
}

/// Content nothing compiled answers is a failed open to `include`: an `E_WARNING` through the
/// program's error handler and `false`, so a cache that catches it takes a miss. The file is not
/// recorded as included, `require` fails as before, and it holds in a web request too.
#[test]
fn no_interpreter_include_of_uncompiled_content_warns_and_answers_false() {
    let dir = make_test_dir("include_refused");
    fs::create_dir_all(dir.join("cache")).unwrap();
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::write(dir.join("cache/sub.php"), "<?php\nreturn 'sub';\n").unwrap();
    fs::write(dir.join("cache/list.php"), "<?php\nreturn 'built';\n").unwrap();
    fs::write(
        dir.join("vendor/acme/Loader.php"),
        r#"<?php
function attempt(string $path, bool $once): string {
    set_error_handler(function (int $level, string $message): bool {
        throw new ErrorException($message, 0, $level);
    });
    try {
        $value = $once ? include_once $path : include $path;
        return 'value ' . var_export($value, true);
    } catch (ErrorException $e) {
        return ($e->getSeverity() === E_WARNING ? 'miss ' : 'other ') . $e->getMessage();
    } finally {
        restore_error_handler();
    }
}
function run(string $base): void {
    foreach (['/out.php', '/cache/list.php'] as $name) {
        $path = $base . $name;
        file_put_contents($path, "<?php\nreturn new ArrayObject([time()]);\n");
        echo str_replace($base, 'DIR', attempt($path, false)), "\n";
        echo str_replace($base, 'DIR', attempt($path, true)), "\n";
        echo var_export(@include $path, true), "\n";
        echo var_export(@include_once $path, true), "\n";
        file_put_contents($path, "<?php\nreturn 'readable';\n");
        echo attempt($path, true), "\n";
        echo var_export(include_once $path, true), "\n";
    }
    echo str_replace($base, 'DIR', var_export(include $base . '/cache/sub.php', true)), "\n";
    file_put_contents($base . '/out.php', "<?php\nreturn time() + 1;\n");
    $seen = include $base . '/out.php';
    echo var_export($seen, true), "\n";
    try {
        require $base . '/out.php';
        echo "required\n";
    } catch (Error $e) {
        echo str_replace($base, 'DIR', $e->getMessage()), "\n";
    }
    file_put_contents($base . '/cache/list.php', "<?php\nreturn 'built';\n");
    @unlink($base . '/out.php');
}
"#,
    )
    .unwrap();
    fs::write(dir.join("main.php"), "<?php\nrequire __DIR__ . '/vendor/acme/Loader.php';\nrun(__DIR__);\n")
        .unwrap();
    fs::write(dir.join("elephc.toml"), "[build]\ninclude = [\"cache\"]\n").unwrap();
    compile_ok(&dir, &[]);
    let warning = |path: &str| {
        format!("include(DIR/{path}): the file's content was not compiled into this program, rebuild it")
    };
    let block = |name: &str| {
        format!(
            "miss {}\nmiss include_once(DIR/{name}): the file's content was not compiled into this program, rebuild it\n\
             false\nfalse\nvalue 'readable'\ntrue\n",
            warning(name)
        )
    };
    let output = run(&dir);
    let stdout = text(&output.stdout);
    let stdout = stdout.replace(&dir.canonicalize().unwrap().display().to_string(), "DIR");
    assert!(stdout.starts_with(&format!("{}{}'sub'\n", block("out.php"), block("cache/list.php"))), "{stdout}");
    assert!(stdout.contains(&format!("Warning: {} in DIR/vendor/acme/Loader.php on line ", warning("out.php"))), "{stdout}");
    assert!(stdout.ends_with("false\nCannot include 'DIR/out.php': its content is not one this build compiled; rebuild the application\n"), "{stdout}");

    fs::write(dir.join("cache/list.php"), "<?php\nreturn 'built';\n").unwrap();
    compile_ok(&dir, &["--web"]);
    let address = {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().to_string()
    };
    let mut server = Command::new(dir.join("main"))
        .args(["--listen", &address, "--workers", "1"])
        .spawn()
        .unwrap();
    let bodies = [web_get(&address, "/"), web_get(&address, "/")];
    server.kill().unwrap();
    server.wait().unwrap();
    for body in bodies {
        let body = body.replace(&dir.canonicalize().unwrap().display().to_string(), "DIR");
        assert!(body.starts_with(&format!("{}{}'sub'\n", block("out.php"), block("cache/list.php"))), "{body}");
    }
}

/// A preload script that requires a generated file which is not there is named: the guard is
/// decided at build time, so without it the refusal only says the include cannot be bounded.
#[test]
fn no_interpreter_names_a_missing_preload_requirement() {
    let dir = make_test_dir("missing_preload");
    fs::create_dir_all(dir.join("config")).unwrap();
    fs::create_dir_all(dir.join("cache")).unwrap();
    fs::write(
        dir.join("config/preload.php"),
        "<?php\nif (file_exists(dirname(__DIR__).'/cache/App.preload.php')) {\n    require dirname(__DIR__).'/cache/App.preload.php';\n}\n",
    )
    .unwrap();
    fs::write(dir.join("main.php"), "<?php\nrequire $argv[1];\n").unwrap();
    fs::write(dir.join("elephc.toml"), "[ini]\n\"opcache.preload\" = \"config/preload.php\"\n").unwrap();
    let refused = compile(&dir, &[]);
    assert!(!refused.status.success());
    let output = text(&refused.stdout);
    let missing = dir.canonicalize().unwrap().join("cache/App.preload.php").display().to_string();
    assert!(output.contains(&format!("warning: the opcache.preload script requires {missing}, which does not exist")), "{output}");
    assert!(output.contains(&format!("hint: {missing}, which the opcache.preload script requires, does not exist")), "{output}");

    // With the file there, neither line is printed.
    fs::write(dir.join("cache/App.preload.php"), "<?php\n").unwrap();
    let refused = compile(&dir, &[]);
    assert!(!text(&refused.stdout).contains("does not exist"), "{}", text(&refused.stdout));
}

/// One `GET` of `query` from the web program at `address`, once it listens: the response body.
fn web_get(address: &str, query: &str) -> String {
    use std::io::{Read, Write};
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut stream = loop {
        match std::net::TcpStream::connect(address) {
            Ok(stream) => break stream,
            Err(error) => assert!(std::time::Instant::now() < deadline, "{error}"),
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    write!(stream, "GET {query} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response.split_once("\r\n\r\n").map(|(_, body)| body.to_string()).unwrap_or_default()
}

/// Writes a project whose `Acme\Vault` is named only by a config file a dependency includes by a
/// computed path, the way FrameworkBundle's `secrets.php` names `SodiumVault`.
fn config_only_class_fixture(prefix: &str, method: &str) -> PathBuf {
    let dir = make_test_dir(prefix);
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::create_dir_all(dir.join("config")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"Acme\\":"vendor/acme/"}}}"#)
        .unwrap();
    fs::write(
        dir.join("vendor/autoload.php"),
        "<?php\nspl_autoload_register(function (string $class): void { require __DIR__ . '/acme/' . substr($class, 5) . '.php'; });\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/acme/Loader.php"),
        "<?php\nnamespace Acme;\nclass Loader {\n    public static function load(string $file): mixed { return require $file; }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("vendor/acme/Vault.php"),
        format!("<?php\nnamespace Acme;\nclass Vault {{\n    public function run(): string {{\n{method}\n    }}\n}}\n"),
    )
    .unwrap();
    fs::write(
        dir.join("config/services.php"),
        "<?php\nreturn static function (): string { return Acme\\Vault::class; };\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/autoload.php';\n$class = Acme\\Loader::load(__DIR__ . '/config/services.php')();\necho (new $class())->run(), \"\\n\";\n",
    )
    .unwrap();
    dir
}

/// A class only a config file names gets the standard-library preludes its methods need: the
/// probe walks the project's data files like the real autoload walk does.
#[test]
fn no_interpreter_probes_the_classes_only_a_config_file_names() {
    let dir = config_only_class_fixture(
        "probe_config_class",
        r#"        $hash = password_hash('x', \PASSWORD_BCRYPT, ['cost' => 4]);
        $db = new \PDO('sqlite::memory:');
        return var_export(password_verify('x', $hash), true) . ' ' . $db->query('SELECT 40 + 2')->fetchColumn();"#,
    );
    compile_ok(&dir, &[]);
    assert_eq!(text(&run(&dir).stdout), "true 42\n");
}

/// A sodium call only a config-named class makes reaches the native package requirement: an
/// undeclared libsodium is refused by name, not by an internal helper symbol.
#[test]
fn no_interpreter_names_libsodium_for_a_config_named_class() {
    let dir = config_only_class_fixture(
        "probe_config_sodium",
        r#"        return sodium_bin2hex(sodium_crypto_box_keypair());"#,
    );
    let output = compile(&dir, &[]);
    let report = format!("{}{}", text(&output.stdout), text(&output.stderr));
    assert!(!output.status.success(), "libsodium is not declared:\n{report}");
    assert!(report.contains("elephc native add libsodium"), "{report}");
    assert!(!report.contains("__elephc_sodium"), "{report}");
}

/// A class file over an interface of a package that is not installed (symfony/cache's
/// `Psr16Cache`) does not fail the build: php only fails when something loads it, and so does the
/// binary, with php's own message.
#[test]
fn no_interpreter_class_file_over_a_missing_interface_fails_when_loaded() {
    let dir = make_test_dir("cw_missing_interface");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    $file = __DIR__ . \"/src/\" . substr($class, 4) . \".php\";\n    if (str_starts_with($class, 'App\\\\') && is_file($file)) { require $file; }\n});\necho \"start\\n\";\ntry { var_dump(class_exists('App\\\\Cache')); } catch (Error $e) { echo $e->getMessage(), \"\\n\"; }\n",
    )
    .unwrap();
    fs::write(dir.join("src/Cache.php"), "<?php\nnamespace App;\nclass Cache implements \\Missing\\CacheInterface {}\n")
        .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// A vendor class named only by a file loaded with `require` is compiled with it.
#[test]
fn no_interpreter_walks_classes_named_by_a_required_file() {
    let dir = make_test_dir("cw_required_file_class");
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::create_dir_all(dir.join("config")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"Acme\\":"vendor/acme/"}}}"#).unwrap();
    fs::write(
        dir.join("vendor/autoload.php"),
        "<?php\nspl_autoload_register(function (string $class): void {\n    if (str_starts_with($class, 'Acme\\\\')) { require __DIR__ . '/acme/' . substr($class, 5) . '.php'; }\n});\n",
    )
    .unwrap();
    fs::write(dir.join("vendor/acme/Vault.php"), "<?php\nnamespace Acme;\nclass Vault { public function keys(): int { return 64; } }\n").unwrap();
    fs::write(dir.join("config/services.php"), "<?php\nreturn new Acme\\Vault();\n").unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/autoload.php';\necho (require __DIR__ . '/config/services.php')->keys(), \"\\n\";\n",
    )
    .unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// A literal include is compiled wherever it stands in an expression, when its file is not one
/// an include unit can answer (here it writes locals the caller then reads).
#[test]
fn no_interpreter_literal_include_is_found_in_every_expression_position() {
    let dir = make_test_dir("cw_include_positions");
    fs::write(dir.join("o.php"), "<?php\n$c = 'stdClass';\n$o = new $c();\n$seen = ($seen ?? 0) + 1;\nreturn get_class($o);\n").unwrap();
    fs::write(dir.join("once.php"), "<?php\n$c = 'stdClass';\n$o = new $c();\nreturn get_class($o);\n").unwrap();
    let main = r#"<?php
function id($v) { return $v; }
function two($a, $b) { echo $a, ' ', $b, "\n"; }
function first() { echo "first "; return 'x'; }
class K {
    public $v;
    public static $s;
    public function __construct($v = null) { $this->v = $v ?? require __DIR__ . '/o.php'; }
    public function m($v) { return $v; }
    public static function n($v) { return $v; }
}
$n = null;
echo strlen(require __DIR__ . '/o.php'), "\n";
echo str_repeat('a', strlen(include __DIR__ . '/o.php')), "\n";
two(first(), require __DIR__ . '/o.php');
echo id(require __DIR__ . '/o.php'), (new K)->m(require __DIR__ . '/o.php'), K::n(require __DIR__ . '/o.php'), "\n";
echo (new K(require __DIR__ . '/o.php'))->v, (new K)->v, "\n";
$a = [1, require __DIR__ . '/o.php', 'k' => require __DIR__ . '/o.php'];
$a[] = require __DIR__ . '/o.php';
echo implode(',', $a), "\n";
K::$s = require __DIR__ . '/o.php';
echo K::$s, "\n";
echo $argc > 0 ? require __DIR__ . '/o.php' : 'n', (require __DIR__ . '/o.php') ? 'y' : 'n', "\n";
echo match ($argc) { 1 => require __DIR__ . '/o.php', default => 'n' }, $n ?? require __DIR__ . '/o.php', "\n";
echo ($argc > 0 && require __DIR__ . '/o.php') ? 'y' : 'n', ($argc > 9 && require __DIR__ . '/o.php') ? 'y' : 'n', "\n";
echo 'a' . (require __DIR__ . '/o.php') . 'b', first() . (require __DIR__ . '/o.php'), "\n";
$arrow = fn() => require __DIR__ . '/o.php';
$closure = function () { return strlen(require __DIR__ . '/o.php'); };
echo $arrow(), $closure(), "\n";
$i = 0;
while ($i++ < 2 && strlen(require __DIR__ . '/o.php')) { echo 'w'; }
foreach ([require __DIR__ . '/o.php'] as $v) { echo $v; }
switch (strlen(require __DIR__ . '/o.php')) { case 8: echo 'y'; break; }
echo "\n", $seen, "\n";
echo strlen(require_once __DIR__ . '/once.php'), "\n";
var_dump(id(include_once __DIR__ . '/once.php'));
"#;
    fs::write(dir.join("main.php"), main).unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// The standard output of `php -n` on the project, diagnostics included.
fn php_plain_stdout(dir: &Path) -> String {
    let output = Command::new("php")
        .args(["-n", "-d", "display_errors=1"])
        .arg(dir.join("main.php"))
        .current_dir(dir)
        .output()
        .expect("php must be installed to pin the reference behaviour");
    text(&output.stdout)
}

/// Writes each `(name, source)` pair into a fresh project, compiles its `main.php` without the
/// interpreter and returns the directory.
fn expression_include_project(prefix: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = make_test_dir(prefix);
    for (name, source) in files {
        fs::write(dir.join(name), source).unwrap();
    }
    let output = compile(&dir, &["@never-link-interpreter"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    dir
}

/// A file required inside an expression runs in the caller's own frame: its variables, `$this`,
/// warnings, exceptions, include-once answers and the order of the operands around it are those
/// of `$x = require`. It ends with php's Error for `func_num_args()` at top level.
/// The output is compared up to `Stack trace:`: include frames are missing there (elephc-nlaw).
#[test]
fn no_interpreter_expression_include_runs_in_the_callers_frame() {
    let dir = expression_include_project(
        "cw_include_frame",
        &[
            ("main.php", r#"<?php
class S { public $v = 1; function go($n) { return array_merge(require __DIR__ . '/cfg.php', ['made2' => $made]); } static function st($n) { return json_encode(require __DIR__ . '/cfg.php'); } }
function f($n) { $r = [1, 'x' => strtoupper(json_encode(require __DIR__ . '/cfg.php'))]; $r[] = $made; $r[] = isset($late) ? 'L' : 'nl'; return $r; }
echo json_encode((new S)->go($argc)), ' ', S::st('s'), ' ', json_encode(f('q')), "\n";
for ($i = 0; $i < 3; $i++) { $all[] = max(count(require __DIR__ . '/cfg.php'), $made); } echo implode(',', $all), " $made\n";
echo strlen(include __DIR__ . '/warn.php'), ' ', $late, ' ', array_key_exists('z', get_defined_vars()) ? 'z' : 'no z', "\n";
echo get_class(require __DIR__ . '/decl.php'), FromFile::A, from_file(), "\n";
var_dump(is_array(require_once __DIR__ . '/cfg.php'), is_bool(require_once __DIR__ . '/cfg.php'));
$t = $argc > 0 ? ['a' => include __DIR__ . '/cfg.php'] : null; echo json_encode($t), "\n";
echo json_encode([require __DIR__ . '/nested.php']), "\n";
try { print_r(require __DIR__ . '/thr.php'); } catch (RuntimeException $e) { echo $e->getMessage(), ' ', $before, ' ', basename($e->getFile()), ':', $e->getLine(), ' ', count($e->getTrace()), "\n"; }
echo json_encode(@include __DIR__ . '/missing.php'), "\n";
"#),
            ("cfg.php", r#"<?php
$made = ($made ?? 0) + 1;
return ['n' => $n ?? 'none', 'made' => $made, 'this' => isset($this) ? get_class($this) : '-'];
"#),
            ("warn.php", r#"<?php
$z = $undefined_one; $late = 'set by file'; return $z === null ? 'null' : 'x';
"#),
            ("decl.php", r#"<?php
class FromFile { const A = 'cA'; } function from_file() { return 'ff'; } return new FromFile;
"#),
            ("nested.php", r#"<?php
return ['in' => require __DIR__ . '/cfg.php', 'args' => func_num_args(), 'fn' => __FUNCTION__, 'line' => __LINE__];
"#),
            ("thr.php", r#"<?php
$before = 'kept'; throw new RuntimeException('from file');
"#),
        ],
    );
    // php's warnings and the uncaught Error go to stdout under `-n`, as in the binary.
    let compiled = text(&run(&dir).stdout);
    let expected = php_plain_stdout(&dir);
    // The stack trace of a compiled build does not list the include frames.
    let head = |out: &str| out.split("Stack trace:").next().unwrap().to_string();
    assert_eq!(head(&compiled), head(&expected));
    assert!(head(&compiled).contains("func_num_args() must be called from a function context"), "{compiled}");
}

/// `$$name`, `extract()`, `compact()` and `get_defined_vars()` in a file required inside an
/// expression see and set the caller's variables.
#[test]
fn no_interpreter_expression_include_shares_dynamic_variables() {
    let dir = expression_include_project(
        "cw_include_dynamic",
        &[
            ("main.php", r#"<?php
function g($n, $m) { echo strtoupper(require __DIR__ . '/dyn.php'), "\n"; echo $dynamic ?? 'undef', ' ', $ex ?? 'undef', "\n"; return implode(',', array_keys(get_defined_vars())); }
echo g(5, 6), "\n";
"#),
            ("dyn.php", r#"<?php
$k = 'dynamic'; $$k = 'viaName'; extract(['ex' => 'viaExtract']); return implode(',', array_keys(get_defined_vars())) . '|' . implode(',', compact('n'));
"#),
        ],
    );
    // `get_defined_vars()` lists the same names; the order of the names only the file adds is a
    // known difference (elephc-0uzx).
    let sorted = |out: &str| {
        out.lines()
            .map(|line| {
                let mut parts: Vec<&str> = line.split([',', '|']).collect();
                parts.sort();
                parts.join(",")
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(sorted(&text(&run(&dir).stdout)), sorted(&php_stdout(&dir)));
}

/// A file required inside a generator, a ternary arm, a short circuit, a `??` operand, a match
/// arm, a loop condition or an arrow function runs only when that place is evaluated, and its
/// early `return` or `throw` behaves as in php.
#[test]
fn no_interpreter_expression_include_follows_control_flow() {
    let dir = expression_include_project(
        "cw_include_flow",
        &[
            ("main.php", r#"<?php
function gen($n) { $x = [require __DIR__ . '/early.php']; yield $x[0]; $n = 5; yield (string) (require __DIR__ . '/early.php'); echo $hits, ' ', $tail ?? 'no tail', "\n"; }
foreach (gen(1) as $v) { echo $v, "\n"; }
function pick($n) { $s = [$n > 0 ? require __DIR__ . '/early.php' : 'none']; return $s[0] . ':' . ($tail ?? 'no tail') . ':' . ($hits ?? 0); }
echo pick(0), ' ', pick(1), ' ', pick(2), "\n";
function guard($n) { try { echo strlen(require __DIR__ . '/boom.php'); } catch (RuntimeException $e) { echo $e->getMessage(), ' ', $seen, "\n"; } }
guard(7);
function short($n) { $r = ($n > 9 && require __DIR__ . '/boom.php') ? 'y' : 'n'; $q = $n ?? require __DIR__ . '/boom.php'; return "$r $q " . ($seen ?? 'unseen'); }
echo short(3), "\n";
function arm($n) { return match (true) { $n > 1 => require __DIR__ . '/early.php', default => 'd' } . ' ' . ($hits ?? 0); }
echo arm(1), ' ', arm(2), "\n";
function loop($n) { $i = 0; while ($i < 3 && strlen(require __DIR__ . '/early.php')) { $i++; } return "$i $hits"; }
echo loop(1), "\n";
$arrow = fn($n) => 'a:' . (require __DIR__ . '/early.php');
echo $arrow(3), "\n";
"#),
            ("early.php", r#"<?php
$hits = ($hits ?? 0) + 1;
if ($n > 1) { return 'early' . $n; }
$tail = 'tail';
return 'late' . $n;
"#),
            ("boom.php", r#"<?php
$seen = ($seen ?? '') . 'b';
throw new RuntimeException('boom ' . $n);
"#),
        ],
    );
    assert_eq!(text(&run(&dir).stdout), php_stdout(&dir));
}

/// A literal include in every child position an expression or a `yield` has, written with a
/// relative path, is compiled in and behaves as in php. The resolver's walk has no wildcard, so
/// a new `ExprKind` has to say how it carries one.
#[test]
fn no_interpreter_literal_include_in_every_child_position() {
    let dir = make_test_dir("cw_include_positions");
    fs::create_dir_all(dir.join("inc")).unwrap();
    fs::write(dir.join("main.php"), r#"<?php
class K { public $v = 'pv'; public static $s = 'sv'; const C = 'cv'; public function m($a = 'm') { return $a; } public static function st($a = 'st') { return $a; } public function __invoke() { return 'inv'; } }
function id($v = null) { return $v; }
echo (require 'inc/n.php') + 2, 4 - (require 'inc/n.php'), "\n";
var_dump((require 'inc/o.php') instanceof K, (require 'inc/o.php') instanceof (require 'inc/c.php'));
echo -(require 'inc/n.php'), !(require 'inc/n.php'), ~(require 'inc/n.php'), @(require 'inc/n.php'), "\n";
echo print(require 'inc/s.php'), (int) (require 'inc/s.php'), "\n";
echo (require 'inc/s.php') ?? 'd', (require 'inc/s.php') ?: 'd', (require 'inc/n.php') ? 't' : 'f', "\n";
echo (require 'inc/s.php') |> strtoupper(...), 5 |> (require 'inc/f.php'), "\n";
echo (require 'inc/a.php')['v'], ['q' => 'r', 'v' => 's'][require 'inc/s.php'], "\n";
echo json_encode([require 'inc/n.php', (require 'inc/s.php') => require 'inc/n.php', ...(require 'inc/a.php')]), "\n";
echo match (require 'inc/n.php') { require 'inc/n.php' => require 'inc/s.php', default => require 'inc/s.php' }, "\n";
echo id(v: require 'inc/s.php'), id(...[require 'inc/s.php']), "\n";
echo (require 'inc/f.php')(21), call_user_func(require 'inc/f.php', 4), "\n";
$name = 'id'; echo $name(require 'inc/s.php'), "\n";
$c = 'K'; $o = new K(require 'inc/s.php'); $d = new $c(require 'inc/s.php');
print_r(new (require 'inc/c.php')); echo "\n";
echo get_class(clone (require 'inc/o.php')), get_class(new (require 'inc/c.php')), "\n";
echo (require 'inc/o.php')->v, (require 'inc/o.php')?->v, (require 'inc/o.php')->{require 'inc/s.php'}, (require 'inc/o.php')?->{require 'inc/s.php'}, "\n";
echo (require 'inc/o.php')->m(require 'inc/s.php'), (require 'inc/o.php')?->m(require 'inc/s.php'), (require 'inc/o.php')?->{'m'}(require 'inc/s.php'), (require 'inc/o.php')->{'m'}(), "\n";
echo K::st(require 'inc/s.php'), (require 'inc/c.php')::st(require 'inc/s.php'), (require 'inc/c.php')::C, (require 'inc/c.php')::$s, K::${(require 'inc/s.php') === 'v' ? 's' : 'x'}, "\n";
echo (require 'inc/o.php')::class, (require 'inc/o.php')::C, "\n";
$fc = (require 'inc/o.php')->m(...); echo $fc('fc'), "\n";
$r = [&$o->v]; $x = 'a'; $x .= require 'inc/s.php'; $arr = []; $arr[require 'inc/s.php'] = require 'inc/n.php'; echo $x, json_encode($arr), "\n";
function g1() { yield require 'inc/n.php'; yield (require 'inc/s.php') => require 'inc/n.php'; yield from require 'inc/a.php'; $got = yield include 'inc/s.php'; return require 'inc/s.php'; }
$g = g1(); foreach ($g as $k => $v) { echo $k, '=', $v, ';'; } echo $g->getReturn(), "\n";
$arrow = fn() => require 'inc/s.php'; $cl = function () { return require 'inc/s.php'; }; echo $arrow(), $cl(), "\n";
try { throw (require 'inc/o.php') instanceof K ? new Exception(require 'inc/s.php') : null; } catch (Exception $e) { echo $e->getMessage(), "\n"; }
switch (require 'inc/n.php') { case require 'inc/n.php': echo 'sw'; break; } echo "\n";
if (false) {} elseif (require 'inc/n.php') { echo 'ei'; } do {} while (!(require 'inc/n.php')); echo "\n";
echo (static function () { static $z = 0; return isset((require 'inc/a.php')['v']) && !empty((require 'inc/a.php')['v']); })() ? 'yes' : 'no', "\n";
echo "i{$o->m(require 'inc/s.php')}", "\n";
"#).unwrap();
    fs::write(dir.join("inc/n.php"), r#"<?php return 1;
"#).unwrap();
    fs::write(dir.join("inc/s.php"), r#"<?php return 'v';
"#).unwrap();
    fs::write(dir.join("inc/a.php"), r#"<?php return ['v' => 2, 'w' => 3];
"#).unwrap();
    fs::write(dir.join("inc/o.php"), r#"<?php return new K;
"#).unwrap();
    fs::write(dir.join("inc/f.php"), r#"<?php return function ($x = 0) { return $x * 2; };
"#).unwrap();
    fs::write(dir.join("inc/c.php"), r#"<?php return 'K';
"#).unwrap();
    let output = compile(&dir, &["@never-link-interpreter"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(text(&run(&dir).stdout), php_plain_stdout(&dir));
}

/// Writes the files of one fixture, builds its `main.php` and returns what the binary prints.
fn run_files(prefix: &str, files: &[(&str, &str)]) -> String {
    let dir = make_test_dir(prefix);
    for (path, body) in files {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    compile_ok(&dir, &[]);
    text(&run(&dir).stdout)
}

/// Parent, traits and interfaces load through the autoloader before the class is declared.
#[test]
fn test_dependencies_load_before_the_child_in_php_order() {
    let out = run_files(
        "dependencies_load_before_the_child_in_php_order",
        &[
            ("load.php", r#"<?php
spl_autoload_register(function ($c) {
    echo "load $c\n";
    switch ($c) {
        case 'GP': require __DIR__ . '/src/GP.php'; break;
        case 'P': require __DIR__ . '/src/P.php'; break;
        case 'I0': require __DIR__ . '/src/I0.php'; break;
        case 'I': require __DIR__ . '/src/I.php'; break;
        case 'J': require __DIR__ . '/src/J.php'; break;
        case 'T2': require __DIR__ . '/src/T2.php'; break;
        case 'T': require __DIR__ . '/src/T.php'; break;
        case 'C': require __DIR__ . '/src/C.php'; break;
        case 'E': require __DIR__ . '/src/E.php'; break;
    }
});
"#),
            ("main.php", r#"<?php
require __DIR__ . '/load.php';
var_dump(class_exists("C"), class_exists("C", false), enum_exists("E"));
$o = new C; echo get_parent_class($o), " ", ($o instanceof I0) ? 1 : 0, "\n";
"#),
            ("src/C.php", r#"<?php
echo "file C\n"; class C extends P implements I, J { use T; } echo "end C\n";
"#),
            ("src/E.php", r#"<?php
echo "file E\n"; enum E implements I { case A; }
"#),
            ("src/GP.php", r#"<?php
echo "file GP\n"; class GP {}
"#),
            ("src/I.php", r#"<?php
echo "file I\n"; interface I extends I0 {}
"#),
            ("src/I0.php", r#"<?php
echo "file I0\n"; interface I0 {}
"#),
            ("src/J.php", r#"<?php
echo "file J\n"; interface J {}
"#),
            ("src/P.php", r#"<?php
echo "file P ", var_export(class_exists("C", false), true), "\n";
class P extends GP {}
"#),
            ("src/T.php", r#"<?php
echo "file T\n"; trait T { use T2; }
"#),
            ("src/T2.php", r#"<?php
echo "file T2\n"; trait T2 {}
"#),
        ],
    );
    assert_eq!(out, r#"load C
file C
load P
file P false
load GP
file GP
load T
file T
load T2
file T2
load I
file I
load I0
file I0
load J
file J
end C
load E
file E
bool(true)
bool(true)
bool(true)
P 1
"#);
}

/// A parent, interface or trait no loader provides is a catchable Error and the child stays undeclared.
#[test]
fn test_missing_dependency_throws_and_leaves_the_child_undeclared() {
    let out = run_files(
        "missing_dependency_throws_and_leaves_the_child_undeclared",
        &[
            ("load.php", r#"<?php
spl_autoload_register(function ($c) {
    echo "load $c\n";
    switch ($c) {
        case 'C1': require __DIR__ . '/src/C1.php'; break;
        case 'C2': require __DIR__ . '/src/C2.php'; break;
        case 'C3': require __DIR__ . '/src/C3.php'; break;
    }
});
function later(): void { require __DIR__ . '/src/P.php'; require __DIR__ . '/src/I.php'; require __DIR__ . '/src/T.php'; }
"#),
            ("main.php", r#"<?php
require __DIR__ . '/load.php';
$p = $argc > 5 ? 'X' : 'C';
foreach (['1', '2', '3'] as $k) {
    $c = $p . $k;
    try { var_dump(class_exists($c)); } catch (Error $e) { echo get_class($e), ": ", $e->getMessage(), " ", basename($e->getFile()), ":", $e->getLine(), "\n"; }
    var_dump(class_exists($c, false));
}
later();
echo "after\n";
"#),
            ("src/C1.php", r#"<?php
class C1 extends P {}
"#),
            ("src/C2.php", r#"<?php
class C2 implements I {}
"#),
            ("src/C3.php", r#"<?php
class C3 { use T; }
"#),
            ("src/I.php", r#"<?php
interface I {}
"#),
            ("src/P.php", r#"<?php
class P {}
"#),
            ("src/T.php", r#"<?php
trait T {}
"#),
        ],
    );
    assert_eq!(out, r#"load C1
load P
Error: Class "P" not found C1.php:2
bool(false)
load C2
load I
Error: Interface "I" not found C2.php:2
bool(false)
load C3
load T
Error: Trait "T" not found C3.php:2
bool(false)
after
"#);
}

/// `new`, static call, constant, `class_exists()` and an anonymous class load dependencies once.
#[test]
fn test_every_runtime_named_use_loads_the_dependencies_once() {
    let out = run_files(
        "every_runtime_named_use_loads_the_dependencies_once",
        &[
            ("load.php", r#"<?php
spl_autoload_register(function ($c) {
    echo "load $c\n";
    switch (ltrim($c, "\\")) {
        case 'PNew': require __DIR__ . '/src/PNew.php'; break;
        case 'CNew': require __DIR__ . '/src/CNew.php'; break;
        case 'PCall': require __DIR__ . '/src/PCall.php'; break;
        case 'CCall': require __DIR__ . '/src/CCall.php'; break;
        case 'PConst': require __DIR__ . '/src/PConst.php'; break;
        case 'CConst': require __DIR__ . '/src/CConst.php'; break;
        case 'PExists': require __DIR__ . '/src/PExists.php'; break;
        case 'CExists': require __DIR__ . '/src/CExists.php'; break;
        case 'PIsA': require __DIR__ . '/src/PIsA.php'; break;
        case 'CIsA': require __DIR__ . '/src/CIsA.php'; break;
        case 'PUnser': require __DIR__ . '/src/PUnser.php'; break;
        case 'CUnser': require __DIR__ . '/src/CUnser.php'; break;
        case 'PRefl': require __DIR__ . '/src/PRefl.php'; break;
        case 'CRefl': require __DIR__ . '/src/CRefl.php'; break;
        case 'AP': require __DIR__ . '/src/AP.php'; break;
        case 'AI': require __DIR__ . '/src/AI.php'; break;
    }
});
"#),
            ("main.php", r#"<?php
require __DIR__ . '/load.php';
function run(string $c, string $p): void {
    $n = $c . 'New'; echo get_parent_class(new $n), "\n";
    $n = $c . 'Call'; echo $n::hi(), "\n";
    $n = $c . 'Const'; echo $n::K, "\n";
    $n = $c . 'Exists'; var_dump(class_exists($n), class_exists($p . 'Exists', false));
    $o = new class extends AP implements AI {};
    echo $o->who(), " ", ($o instanceof AI) ? 1 : 0, "\n";
    var_dump(class_exists($c . 'New', false), class_exists($p . 'New', false));
}
$c = $argc > 5 ? 'X' : 'C';
$p = $argc > 5 ? 'Y' : 'P';
run($c, $p);
run($c, $p);
"#),
            ("src/AI.php", r#"<?php
echo "file AI\n";
interface AI {}
"#),
            ("src/AP.php", r#"<?php
echo "file AP\n";
class AP { public function who() { return "anon child of AP"; } }
"#),
            ("src/CCall.php", r#"<?php
class CCall extends PCall { const K = "kCall"; public static function hi() { return "hiCall"; } }
"#),
            ("src/CConst.php", r#"<?php
class CConst extends PConst { const K = "kConst"; public static function hi() { return "hiConst"; } }
"#),
            ("src/CExists.php", r#"<?php
class CExists extends PExists { const K = "kExists"; public static function hi() { return "hiExists"; } }
"#),
            ("src/CIsA.php", r#"<?php
class CIsA extends PIsA { const K = "kIsA"; public static function hi() { return "hiIsA"; } }
"#),
            ("src/CNew.php", r#"<?php
class CNew extends PNew { const K = "kNew"; public static function hi() { return "hiNew"; } }
"#),
            ("src/CRefl.php", r#"<?php
class CRefl extends PRefl { const K = "kRefl"; public static function hi() { return "hiRefl"; } }
"#),
            ("src/CUnser.php", r#"<?php
class CUnser extends PUnser { const K = "kUnser"; public static function hi() { return "hiUnser"; } }
"#),
            ("src/PCall.php", r#"<?php
echo "file PCall ", var_export(class_exists("CCall", false), true), "\n";
class PCall {}
"#),
            ("src/PConst.php", r#"<?php
echo "file PConst ", var_export(class_exists("CConst", false), true), "\n";
class PConst {}
"#),
            ("src/PExists.php", r#"<?php
echo "file PExists ", var_export(class_exists("CExists", false), true), "\n";
class PExists {}
"#),
            ("src/PIsA.php", r#"<?php
echo "file PIsA ", var_export(class_exists("CIsA", false), true), "\n";
class PIsA {}
"#),
            ("src/PNew.php", r#"<?php
echo "file PNew ", var_export(class_exists("CNew", false), true), "\n";
class PNew {}
"#),
            ("src/PRefl.php", r#"<?php
echo "file PRefl ", var_export(class_exists("CRefl", false), true), "\n";
class PRefl {}
"#),
            ("src/PUnser.php", r#"<?php
echo "file PUnser ", var_export(class_exists("CUnser", false), true), "\n";
class PUnser {}
"#),
        ],
    );
    assert_eq!(out, r#"load CNew
load PNew
file PNew false
PNew
load CCall
load PCall
file PCall false
hiCall
load CConst
load PConst
file PConst false
kConst
load CExists
load PExists
file PExists false
bool(true)
bool(true)
load AP
file AP
load AI
file AI
anon child of AP 1
bool(true)
bool(true)
PNew
hiCall
kConst
bool(true)
bool(true)
anon child of AP 1
bool(true)
bool(true)
"#);
}

/// A class is bound while its file compiles only if its parent is declared already.
#[test]
fn test_a_class_binds_early_only_when_its_parent_is_declared() {
    let out = run_files(
        "a_class_binds_early_only_when_its_parent_is_declared",
        &[
            ("load.php", r#"<?php
spl_autoload_register(function ($c) {
    echo "load $c\n";
    switch ($c) {
        case 'Base': require __DIR__ . '/src/Base.php'; break;
        case 'Known': require __DIR__ . '/src/Known.php'; break;
        case 'Child': require __DIR__ . '/src/Child.php'; break;
    }
});
"#),
            ("main.php", r#"<?php
require __DIR__ . '/load.php';
$c = $argc > 5 ? 'X' : 'Child';
var_dump(class_exists($c), class_exists('Base', false));
var_dump(class_exists($argc > 5 ? 'X' : 'Known'));
require __DIR__ . '/src/Late.php';
"#),
            ("src/Base.php", r#"<?php
echo "file Base ", var_export(class_exists("Child", false), true), "\n";
class Base {}
"#),
            ("src/Child.php", r#"<?php
class Child extends Base {}
echo "end Child\n";
"#),
            ("src/Known.php", r#"<?php
class Known {}
"#),
            ("src/Late.php", r#"<?php
echo "before ", var_export(class_exists("Late", false), true), "\n";
class Late extends Known {}
"#),
        ],
    );
    assert_eq!(out, r#"load Child
load Base
file Base false
end Child
bool(true)
bool(true)
load Known
bool(true)
before true
"#);
}

/// A project whose `elephc.toml` lists `entries`, with two cache directories that declare the
/// same function, return different data under the same relative path, and hold byte-identical
/// files. The includes of computed paths sit in a dependency, as a framework's do.
fn listed_cache_fixture(prefix: &str, entries: &str) -> PathBuf {
    let dir = make_test_dir(prefix);
    fs::write(dir.join("elephc.toml"), format!("[build]\ninclude = {entries}\n")).unwrap();
    for env in ["dev", "test"] {
        let cache = dir.join("var").join(env);
        fs::create_dir_all(cache.join("nested")).unwrap();
        fs::write(cache.join("routes.php"), format!("<?php\necho \"loading {env}\\n\";\nreturn ['env' => '{env}'];\n")).unwrap();
        fs::write(
            cache.join("helpers.php"),
            format!("<?php\nfunction cache_env(): string {{ return '{env}'; }}\nreturn 'helpers {env}';\n"),
        )
        .unwrap();
        fs::write(cache.join("Template.php"), "<?php\nclass Template { public function render(): string { return 'body'; } }\n").unwrap();
        fs::write(cache.join("nested/where.php"), "<?php\nreturn [__DIR__, __FILE__];\n").unwrap();
        fs::write(cache.join("routes.php.meta"), "not php").unwrap();
    }
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::write(
        dir.join("vendor/acme/Loader.php"),
        r#"<?php
function run(string $base, string $env): void {
    var_dump(function_exists('cache_env'), class_exists('Template', false));
    $cache = $base . '/var/' . $env;
    var_dump(require $cache . '/routes.php');
    var_dump(require $cache . '/helpers.php');
    var_dump(function_exists('cache_env'), cache_env());
    require_once $cache . '/Template.php';
    var_dump(class_exists('Template', false), (new Template())->render());
    var_dump(str_replace($base, 'DIR', require $cache . '/nested/where.php'));
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/vendor/acme/Loader.php';\nrun(__DIR__, $argv[1]);\n",
    )
    .unwrap();
    dir
}

/// `[build] include` compiles the listed directories, files and globs: each run-time include gets
/// the unit of its own path, and nothing of a listed file is visible or runs before it.
#[test]
fn no_interpreter_include_list_compiles_two_cache_directories_as_php_runs_them() {
    for (prefix, entries) in [("list_dirs", r#"["var/dev", "var/test"]"#), ("list_glob", r#"["var/*/*.php", "var/**/where.php"]"#)] {
        let dir = listed_cache_fixture(prefix, entries);
        compile_ok(&dir, &[]);
        assert!(!links_interpreter(&dir), "listed files are compiled, not interpreted");
        for env in ["dev", "test"] {
            let ours = Command::new(dir.join("main")).arg(env).current_dir(&dir).output().unwrap();
            let php = Command::new("php")
                .args(["-n", "-d", "display_errors=stderr"])
                .arg(dir.join("main.php"))
                .arg(env)
                .current_dir(&dir)
                .output()
                .expect("php must be installed to pin the reference behaviour");
            assert_eq!(text(&ours.stdout), text(&php.stdout), "{entries} {env}: {}", text(&ours.stderr));
        }
    }
}

/// Two listed files that share an interface name with different contents stop the build, naming the
/// interface, both files and their entries: only classes get a compiled name per file.
#[test]
fn no_interpreter_include_list_reports_an_interface_declared_with_two_contents() {
    let dir = listed_cache_fixture("list_clash", r#"["var/dev", "var/test/Template.php"]"#);
    for (env, constant) in [("dev", 1), ("test", 2)] {
        fs::write(
            dir.join("var").join(env).join("Template.php"),
            format!("<?php\ninterface Shape {{ const N = {constant}; }}\nclass Template implements Shape {{ public function render(): string {{ return 'x'; }} }}\n"),
        )
        .unwrap();
    }
    let refused = compile(&dir, &[]);
    assert!(!refused.status.success());
    let output = format!("{}{}", text(&refused.stdout), text(&refused.stderr));
    for needle in ["Shape is declared", "var/dev/Template.php", "var/test/Template.php", "entry `var/test/Template.php`", "entry `var/dev`", "only classes may share a name"] {
        assert!(output.contains(needle), "missing {needle:?} in:\n{output}");
    }
}

/// One cache directory's `Page` class: the same PHP names as its sibling, other contents. `test`
/// differs from `dev` in an expression too, so the two files have no common shape.
fn shared_class_file(env: &str) -> String {
    let test = if env == "dev" { "$this instanceof Page" } else { "true" };
    format!(
        r#"<?php
namespace N;
abstract class Base{env} {{
    public function __construct(protected string $env) {{}}
    public function who(): string {{ return static::class . '|' . $this::class . '|' . get_class($this) . '|' . self::class; }}
}}
class Page extends Base{env} {{
    const ENV = '{env}';
    private static int $n = 0;
    public $p{env} = 1;
    public static function make(string $e): self {{ self::$n++; return new self($e); }}
    public function render(): string {{ return __METHOD__ . ' ' . self::ENV . ' ' . Page::ENV . ' ' . Page::class . ' ' . $this->env . ' ' . self::$n . ({test} ? ' yes' : ' no'); }}
    public function fail(int $a): void {{ throw new \LogicException('{env} ' . $a); }}
}}
class Page___1 extends Page {{ public function name(): string {{ return '{env}' . parent::ENV; }} }}
"#
    )
}

/// What a program sees of the shared class through every kind of run-time name.
const SHARED_CLASS_PROBE: &str = r#"<?php
$env = $argv[1];
$c = 'N\Page';
var_dump(class_exists($c, false), class_exists('N\Page', false));
require_once __DIR__ . '/vendor/load.php';
load(__DIR__ . '/var/' . $env . '/T.php');
load(__DIR__ . '/var/' . $env . '/T.php');
var_dump(class_exists($c, false), class_exists('N\Page', false), class_exists('\n\PAGE'), class_exists($c . '___1', false));
var_dump(interface_exists($c), trait_exists($c), enum_exists($c));
$o = new $c('E1');
echo $o->render(), "\n", $o->who(), "\n", $c::make('E2')->render(), "\n";
$k = $c . '___1';
$q = new $k('E3');
echo $q->name(), ' ', $q->who(), ' ', get_parent_class($q), "\n";
var_dump($o instanceof $c, $q instanceof $c, is_a($q, $c), is_a($k, $c, true), is_subclass_of($q, 'N\Page'), $o);
echo $c::ENV, ' ', constant($c . '::ENV'), ' ', defined($c . '::ENV') ? 'defined' : 'undefined', "\n";
echo call_user_func([$c, 'make'], 'a')->render(), ($c . '::make')('b')->render(), call_user_func($c . '::make', 'c')->render(), "\n";
var_dump(is_callable([$c, 'make']), is_callable($c . '::make'), is_callable($c . '::nope'));
foreach (array_map($c . '::make', ['x', 'y']) as $made) { echo $made->render(), "\n"; }
try { call_user_func($c . '::nope'); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
print_r(array_values(array_filter(get_declared_classes(), fn($n) => str_starts_with($n, 'N\\'))));
$r = new ReflectionClass($c);
echo $r->getName(), ' ', $r->getShortName(), ' ', basename(dirname($r->getFileName())), ' ', $r->newInstance('R')->render(), "\n";
echo (new ReflectionMethod($c, 'render'))->invoke($o), ' ', (new ReflectionProperty($c, 'p' . $env))->getName(), "\n";
var_dump(method_exists($c, 'render'), property_exists($c, 'pdev'), class_parents($q), get_class_methods($c), get_class_vars($c));
echo serialize($o), "\n", unserialize(serialize($o))->render(), "\n";
var_export($o);
try { $o->fail(3); } catch (Exception $e) { echo str_replace(__DIR__, '', $e->getTraceAsString()), "\n"; }
try { $o->nope(); } catch (Error $e) { echo $e->getMessage(), "\n"; }
"#;

/// A project listing `var/dev` and `var/test`, whose `T.php` files declare the same classes.
fn shared_class_fixture(prefix: &str, main: &str) -> PathBuf {
    let dir = make_test_dir(prefix);
    fs::write(dir.join("elephc.toml"), "[build]\ninclude = [\"var/dev\", \"var/test\"]\n").unwrap();
    for env in ["dev", "test"] {
        fs::create_dir_all(dir.join("var").join(env)).unwrap();
        fs::write(dir.join("var").join(env).join("T.php"), shared_class_file(env)).unwrap();
    }
    fs::create_dir_all(dir.join("vendor")).unwrap();
    fs::write(dir.join("vendor/load.php"), "<?php\nfunction load(string $file): void { require_once $file; }\n").unwrap();
    fs::write(dir.join("main.php"), main).unwrap();
    dir
}

/// Asserts that `main` prints what php prints for each environment argument.
fn assert_each_environment_matches_php(dir: &Path) {
    for env in ["dev", "test"] {
        let run = |program: &mut Command| {
            let output = program.arg(env).current_dir(dir).output().expect("program must start");
            text(&output.stdout)
        };
        let expected = run(Command::new("php")
            .args(["-d", "display_errors=stderr", "-d", "log_errors=0"])
            .arg(dir.join("main.php")));
        assert!(expected.contains(&format!("{env}{env}")), "{expected}");
        assert_eq!(run(&mut Command::new(dir.join("main"))), expected, "{env}");
    }
}

/// Two listed files may declare one class name with different contents, as the Twig templates of a
/// prod and a dev cache do: each run includes one of them and gets that file's class through every
/// run-time name (`new`, `::`, `instanceof`, callables, Reflection, the introspection functions).
#[test]
fn no_interpreter_include_list_compiles_a_class_declared_with_two_contents() {
    let dir = shared_class_fixture("list_shared_class", SHARED_CLASS_PROBE);
    compile_ok(&dir, &["@never-link-interpreter"]);
    assert_each_environment_matches_php(&dir);
}

/// The same when `opcache.preload` has already compiled one of the two files, and when a third
/// listed file repeats the preloaded file's bytes.
#[test]
fn no_interpreter_include_list_shares_a_class_with_a_preloaded_file() {
    for same in [false, true] {
        let dir = shared_class_fixture("list_preloaded_class", SHARED_CLASS_PROBE);
        if same {
            // `test` runs dev's bytes: what it prints is dev's environment.
            fs::copy(dir.join("var/dev/T.php"), dir.join("var/test/T.php")).unwrap();
            fs::write(dir.join("main.php"), SHARED_CLASS_PROBE.replace("'p' . $env", "'pdev'")).unwrap();
        }
        fs::write(
            dir.join("preload.php"),
            "<?php\nif (in_array(PHP_SAPI, ['cli'], true)) { return; }\nrequire __DIR__ . '/var/test/T.php';\n",
        )
        .unwrap();
        let toml = fs::read_to_string(dir.join("elephc.toml")).unwrap();
        fs::write(
            dir.join("elephc.toml"),
            format!("{toml}[ini]\n\"opcache.enable_cli\" = true\n\"opcache.preload\" = \"preload.php\"\n"),
        )
        .unwrap();
        compile_ok(&dir, &["@never-link-interpreter"]);
        if same {
            for env in ["dev", "test"] {
                let run = |mut program: Command| text(&program.current_dir(&dir).output().unwrap().stdout);
                let mut php = Command::new("php");
                php.args(["-d", "display_errors=stderr", "-d", "log_errors=0"]).arg(dir.join("main.php")).arg(env);
                let mut binary = Command::new(dir.join("main"));
                binary.arg(env);
                // Reflection names the file whose unit both share; php names the included one.
                let neutral = |out: String| out.replace("N\\Page Page test ", "N\\Page Page dev ");
                let expected = neutral(run(php));
                assert!(expected.contains("devdev"), "{expected}");
                assert_eq!(neutral(run(binary)), expected, "{env}");
            }
        } else {
            assert_each_environment_matches_php(&dir);
        }
    }
}

/// The run-time names of a shared class release what they allocate.
#[test]
fn no_interpreter_include_list_shared_class_lookups_do_not_leak() {
    let dir = shared_class_fixture(
        "list_shared_class_leak",
        r#"<?php
require __DIR__ . '/vendor/load.php';
load(__DIR__ . '/var/' . ($argc > 1 ? 'dev' : 'test') . '/T.php');
$c = 'N\Page' . ($argc > 5 ? 'x' : '');
for ($i = 0; $i < 3; $i++) {
    $d = $c . ($i % 2 ? '' : '___1');
    $o = new $d('e');
    $n = count(get_class_methods($d)) + count(class_parents($d)) + count(get_class_vars($d));
    echo $n, $o instanceof $c ? 'i' : '-', is_a($o, $d) ? 'a' : '-', $d::make('m')->render(), constant($d . '::ENV');
    echo (new ReflectionClass($d))->getName(), (new ReflectionMethod($d, 'render'))->name, ($d . '::make')('s')->render();
    echo implode(',', array_map(fn($p) => $p->render(), array_map($d . '::make', ['x']))), unserialize(serialize($o))->render(), "\n";
}
"#,
    );
    compile_ok(&dir, &["@never-link-interpreter", "--heap-debug"]);
    let output = run(&dir);
    assert_eq!(text(&output.stdout), php_stdout(&dir));
    assert!(text(&output.stderr).contains("HEAP DEBUG: leak summary: clean"), "{}", text(&output.stderr));
}

/// A name `class_alias()` registers at run time answers in the same lookups: the class relations,
/// the introspection functions, constants, callables of every spelling, and Reflection.
#[test]
fn no_interpreter_runtime_class_alias_answers_every_by_name_lookup() {
    let source = r#"<?php
class Ancestor { public $base = 1; }
class Aa extends Ancestor {
    const K = 'k';
    public $own = 2;
    public static function mk($x) { return static::class . $x; }
    public static function desc($a, $b) { return $b <=> $a; }
    public static function odd($x) { return $x % 2 == 1; }
    public static function add($c, $x) { return $c + $x; }
    public static function up($s, $p = 0) { return strtoupper($s); }
    public function in() {}
}
$n = ($argc > 5 ? 'B' : 'A') . 'l';
class_alias('Aa', $n);
$o = new Aa;
var_dump($o instanceof $n, is_a($o, $n), is_a($n, 'Ancestor', true), is_subclass_of($n, 'Ancestor'), get_parent_class($n));
var_dump(method_exists($n, 'mk'), property_exists($n, 'own'), constant($n . '::K'), defined($n . '::K'), defined($n . '::Z'));
echo implode(',', class_parents($n)), ' ', implode(',', get_class_methods($n)), ' ', implode(',', array_keys(get_class_vars($n))), "\n";
echo ($n . '::mk')('1'), call_user_func($n . '::mk', 2), call_user_func([$n, 'mk'], 3), implode(',', array_map('\\' . $n . '::mk', [4, 5])), "\n";
var_dump(is_callable($n . '::mk'), is_callable([$n, 'mk']), is_callable($n . '::no'), is_callable('Zz::mk'));
$a = [3, 1, 2];
usort($a, $n . '::desc');
echo implode(',', $a), implode(',', array_filter($a, $n . '::odd')), array_reduce($a, $n . '::add', 0), "\n";
ob_start($n . '::up');
echo 'abc';
ob_end_flush();
foreach (['::no', '::in'] as $m) {
    try { ($n . $m)(); } catch (Error $e) { echo "\n", $e->getMessage(); }
    try { call_user_func($n . $m); } catch (Error $e) { echo "\n", $e->getMessage(); }
}
echo "\n", Closure::fromCallable($n . '::mk')('k'), (new ReflectionClass($n))->getName(), (new ReflectionMethod($n, 'mk'))->class;
echo (new ReflectionProperty($n, 'own'))->class, (new ReflectionClassConstant($n, 'K'))->getValue(), "\n";
"#;
    let (stdout, heap, dir) = closed_run("cw_runtime_alias_lookups", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert!(stdout.contains("Aa1Aa2Aa3Aa4,Aa5"), "{stdout}");
    assert!(heap.contains("leak summary: clean"), "{heap}");
}

/// A closure mapped over a list the call first copies to a hash (objects, floats) releases that copy
/// and its stack slot on every call, also when the closure is called without a descriptor.
#[test]
fn no_interpreter_array_map_closure_releases_its_normalized_source() {
    let source = r#"<?php
class P { public function __construct(protected string $e) {} public function r(): string { return $this->e; } }
function total(array $list): int { $n = 0; for ($i = 0; $i < 200; $i++) { $n += count(array_map(fn($p) => $p->r(), $list)); } return $n; }
$made = array_map(fn($x) => new P($x), ['a', 'b']);
echo implode(',', array_map(fn($p) => $p->r(), $made)), count(array_map(fn($f) => $f * 2, [1.5, 2.5])), total($made), "\n";
"#;
    let (stdout, heap, dir) = closed_run("cw_array_map_normalized", source);
    assert_eq!(stdout, php_stdout(&dir));
    assert_eq!(stdout, "a,b2400\n");
    assert!(heap.contains("leak summary: clean"), "{heap}");
}

/// An entry that names nothing usable, or a misspelled key, stops the build naming it.
#[test]
fn no_interpreter_include_list_rejects_unusable_entries() {
    for (entries, needle) in [
        (r#"["var/prod"]"#, "`var/prod` does not exist"),
        (r#"["var/*/*.twig"]"#, "`var/*/*.twig` matches no PHP file"),
        (r#"["var/dev/routes.php.meta"]"#, "`var/dev/routes.php.meta` is not a PHP file"),
        (r#"["../outside.php"]"#, "`../outside.php` leaves the project directory"),
    ] {
        let dir = listed_cache_fixture("list_bad", entries);
        fs::write(dir.parent().unwrap().join("outside.php"), "<?php\nreturn 1;\n").unwrap();
        let refused = compile(&dir, &[]);
        assert!(!refused.status.success(), "{entries}");
        let output = format!("{}{}", text(&refused.stdout), text(&refused.stderr));
        assert!(output.contains(needle), "missing {needle:?} in:\n{output}");
    }
    let dir = listed_cache_fixture("list_key", "[]");
    fs::write(dir.join("elephc.toml"), "[build]\nincldue = []\n").unwrap();
    let refused = compile(&dir, &[]);
    assert!(!refused.status.success());
    assert!(format!("{}{}", text(&refused.stdout), text(&refused.stderr)).contains("incldue"));
}

/// Listed files include one another as a container cache does: a loader that returns early on
/// `class_exists` or `include_once`s its siblings, requires by `__DIR__` and by a computed path,
/// two loaders sharing a third file, and a class whose parent is a listed sibling.
#[test]
fn no_interpreter_include_list_accepts_listed_files_that_include_one_another() {
    let dir = make_test_dir("list_nested");
    fs::create_dir_all(dir.join("cache/sub")).unwrap();
    let files = [
        (
            "cache/dev.php",
            "<?php\nif (class_exists(\\N\\C::class, false)) {\n    return 'again';\n} elseif (!include __DIR__ . '/sub/C.php') {\n    return 'missing';\n}\nrequire_once __DIR__ . '/sub/Helper.php';\ninclude_once __DIR__ . '/sub/Base.php';\ninclude_once __DIR__ . '/sub/Child.php';\nreturn (new \\N\\C())->get() . (new Helper())->get() . (new Child())->both();\n",
        ),
        (
            "cache/test.php",
            "<?php\nrequire __DIR__ . '/sub/Helper.php';\n$name = 'Base';\nrequire __DIR__ . '/sub/' . $name . '.php';\nreturn (new Helper())->get() . (new Base())->name();\n",
        ),
        ("cache/sub/C.php", "<?php\nnamespace N;\n\nclass C\n{\n    public function get(): string { return 'got'; }\n}\n"),
        ("cache/sub/Helper.php", "<?php\nclass Helper\n{\n    public function get(): string { return 'help'; }\n}\n"),
        ("cache/sub/Base.php", "<?php\nclass Base\n{\n    public function name(): string { return static::class; }\n}\n"),
        ("cache/sub/Child.php", "<?php\nclass Child extends Base\n{\n    public function both(): string { return parent::name() . get_parent_class($this); }\n}\n"),
    ];
    for (name, source) in files {
        fs::write(dir.join(name), source).unwrap();
    }
    fs::write(
        dir.join("main.php"),
        "<?php\nfunction seen(): void { var_dump(class_exists('N\\\\C', false), class_exists('Helper', false), class_exists('Base', false), class_exists('Child', false)); }\nforeach (array_slice($argv, 1) as $n) {\n    seen();\n    var_dump(require __DIR__ . '/cache/' . $n . '.php');\n    seen();\n}\n",
    )
    .unwrap();
    fs::write(dir.join("elephc.toml"), "[build]\ninclude = [\"cache\"]\n").unwrap();
    compile_ok(&dir, &[]);
    for envs in [&["dev", "dev"][..], &["test"][..]] {
        let ours = Command::new(dir.join("main")).args(envs).current_dir(&dir).output().unwrap();
        let php = Command::new("php")
            .args(["-n", "-d", "display_errors=stderr"])
            .arg(dir.join("main.php"))
            .args(envs)
            .current_dir(&dir)
            .output()
            .expect("php must be installed to pin the reference behaviour");
        assert_eq!(text(&ours.stdout), text(&php.stdout), "{envs:?}: {}", text(&ours.stderr));
    }
}

/// A method family split between a `[build] include` file and the ordinary closure is widened as
/// one: a class that counts its arguments, in either half, widens its parent and siblings of the
/// other half, so surplus arguments reach it and the build accepts the overrides.
#[test]
fn no_interpreter_include_list_shares_argument_introspection_with_the_closure() {
    let dir = make_test_dir("list_func_args");
    fs::create_dir_all(dir.join("listed")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nclass Base { public function push($a) { return \"base:$a\"; } public function pull($a) { return \"base:$a\"; } }\nclass Near extends Base { public function push($a) { return \"near:$a\"; } public function pull($a) { return 'near:' . implode(',', func_get_args()); } }\nfunction run(Base $b): void { echo $b->push(1, 2, 3), ' ', $b->pull(4, 5), \"\\n\"; }\n$name = 'Far';\nrequire __DIR__ . '/listed/' . $name . '.php';\nrun(new Base());\nrun(new Near());\nrun(new Far());\n",
    )
    .unwrap();
    fs::write(
        dir.join("listed/Far.php"),
        "<?php\nclass Far extends Base { public function push($a) { return \"far:$a:\" . func_num_args() . ':' . implode(',', func_get_args()); } public function pull($a) { return \"far:$a\"; } }\n",
    )
    .unwrap();
    fs::write(dir.join("elephc.toml"), "[build]\ninclude = [\"listed\"]\n").unwrap();
    compile_ok(&dir, &[]);
    let ours = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
    let php = Command::new("php")
        .args(["-n", "-d", "display_errors=stderr"])
        .arg(dir.join("main.php"))
        .current_dir(&dir)
        .output()
        .expect("php must be installed to pin the reference behaviour");
    assert_eq!(text(&ours.stdout), text(&php.stdout), "{}", text(&ours.stderr));
}

/// Builds `dir`'s `main.php`, runs it with `args` and compares its output with php's.
fn assert_listed_output_matches_php(dir: &Path, args: &[&str]) {
    compile_ok(dir, &[]);
    let ours = Command::new(dir.join("main")).args(args).current_dir(dir).output().unwrap();
    let php = Command::new("php")
        .args(["-n", "-d", "display_errors=stderr"])
        .arg(dir.join("main.php"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("php must be installed to pin the reference behaviour");
    assert_eq!(text(&ours.stdout), text(&php.stdout), "{}", text(&ours.stderr));
}

/// One file is declared once however the build reaches it: a `[build] include` file that a literal
/// require names before or after, that a function or a method requires, that an autoloader loads, and that the
/// list itself names through `./` and a symlink. Two files declaring one class stay refused.
#[test]
fn no_interpreter_include_list_declares_a_file_once_however_it_is_reached() {
    let dir = make_test_dir("list_one_file");
    fs::create_dir_all(dir.join("cache")).unwrap();
    for (name, class, value) in [("Before", "Before", "rb"), ("After", "After", "ra"), ("Inner", "Inner", "ri"), ("Loaded", "Loaded", "rl"), ("Method", "Method", "rm")] {
        fs::write(
            dir.join(format!("cache/{name}.php")),
            format!("<?php\nclass {class} {{ public function hi() {{ return \"{value}\"; }} }}\nreturn \"{value}\";\n"),
        )
        .unwrap();
    }
    std::os::unix::fs::symlink("cache", dir.join("link")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nspl_autoload_register(function ($c) { if ($c === 'Loaded') { require __DIR__ . '/cache/Loaded.php'; } });\n$name = $argv[1] ?? 'Before';\nvar_dump(require_once __DIR__ . '/cache/Before.php');\nvar_dump(require_once __DIR__ . '/cache/' . $name . '.php');\nfunction inner() { return require __DIR__ . '/cache/Inner.php'; }\nvar_dump(inner());\nclass Loader { public static function load() { require_once __DIR__ . '/cache/Method.php'; } }\nLoader::load();\necho (new Method)->hi(), \"\\n\";\nvar_dump(require_once __DIR__ . '/cache/' . 'After.php');\necho (new Before)->hi(), (new After)->hi(), (new Inner)->hi(), (new Loaded)->hi(), \"\\n\";\n",
    )
    .unwrap();
    fs::write(dir.join("elephc.toml"), "[build]\ninclude = [\"cache\", \"./cache\", \"link\"]\n").unwrap();
    assert_listed_output_matches_php(&dir, &[]);

    fs::write(dir.join("other.php"), "<?php\nclass Before {}\n").unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\nrequire __DIR__ . '/other.php';\nrequire __DIR__ . '/cache/Before.php';\n",
    )
    .unwrap();
    let refused = compile(&dir, &[]);
    assert!(!refused.status.success());
    let output = format!("{}{}", text(&refused.stdout), text(&refused.stderr));
    assert!(output.contains("Duplicate class declaration: Before"), "{output}");
}

/// The delivered Symfony recipe: `opcache.preload` names a wrapper of the generated preload, whose
/// literal requires name files of the directory `[build] include` lists.
#[test]
fn no_interpreter_include_list_holds_the_files_the_preload_requires() {
    let dir = make_test_dir("list_preload_recipe");
    for sub in ["config", "var/cache/prod/C", "vendor/composer"] {
        fs::create_dir_all(dir.join(sub)).unwrap();
    }
    fs::write(dir.join("var/cache/prod/C/a.php"), "<?php\nclass A { public function hi() { return 'A'; } }\n").unwrap();
    fs::write(
        dir.join("var/cache/prod/App.preload.php"),
        "<?php\nif (in_array(PHP_SAPI, ['cli', 'phpdbg', 'embed'], true)) {\n    return;\n}\nrequire __DIR__.'/C/a.php';\n",
    )
    .unwrap();
    fs::write(
        dir.join("config/preload.php"),
        "<?php\nif (file_exists(dirname(__DIR__).'/var/cache/prod/App.preload.php')) {\n    require dirname(__DIR__).'/var/cache/prod/App.preload.php';\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php\n$n = $argv[1] ?? 'a';\nif (!class_exists('A', false)) { require __DIR__ . '/var/cache/prod/C/' . $n . '.php'; }\necho (new A)->hi(), \"\\n\";\n",
    )
    .unwrap();
    fs::write(
        dir.join("elephc.toml"),
        "[ini]\n\"opcache.enable_cli\" = true\n\"opcache.preload\" = \"config/preload.php\"\n\n[build]\ninclude = [\"var/cache/prod\"]\n",
    )
    .unwrap();
    // Composer's shape: the loader class is required inside a method, and the generated preload
    // requires the autoloader after its CLI guard.
    let files = [
        ("vendor/autoload.php", "<?php\nrequire_once __DIR__ . '/composer/autoload_real.php';\nreturn AutoloaderInit::getLoader();\n"),
        (
            "vendor/composer/autoload_real.php",
            "<?php\nclass AutoloaderInit {\n    public static function loadClassLoader($class) {\n        if ('Composer\\Autoload\\ClassLoader' === $class) { require __DIR__ . '/ClassLoader.php'; }\n    }\n    public static function getLoader() {\n        spl_autoload_register(array('AutoloaderInit', 'loadClassLoader'), true, true);\n        $loader = new \\Composer\\Autoload\\ClassLoader();\n        spl_autoload_unregister(array('AutoloaderInit', 'loadClassLoader'));\n        return $loader;\n    }\n}\n",
        ),
        ("vendor/composer/ClassLoader.php", "<?php\nnamespace Composer\\Autoload;\nclass ClassLoader { public function hi() { return 'loader'; } }\n"),
        (
            "var/cache/prod/App.preload.php",
            "<?php\nif (in_array(PHP_SAPI, ['cli', 'phpdbg', 'embed'], true)) {\n    return;\n}\nrequire dirname(__DIR__, 3).'/vendor/autoload.php';\nrequire __DIR__.'/C/a.php';\n",
        ),
    ];
    for (name, source) in files {
        fs::write(dir.join(name), source).unwrap();
    }
    let mut main = fs::read_to_string(dir.join("main.php")).unwrap();
    main.push_str("require_once __DIR__ . '/vendor/autoload.php';\necho AutoloaderInit::getLoader()->hi(), \"\\n\";\n");
    fs::write(dir.join("main.php"), main).unwrap();
    assert_listed_output_matches_php(&dir, &[]);
}

/// A file required under a condition and then again walks its `require_once` twice at build time;
/// what that once body declares through any include is declared one time, and the include still
/// runs, returns and declares where php does it.
#[test]
fn no_interpreter_require_once_met_again_after_a_branch_declares_once() {
    let loader = "<?php\nclass Loader { public static function load() { require __DIR__ . '/Loaded.php'; } }\n";
    let loaded = "<?php\nclass Loaded { public function hi() { return 'loaded'; } }\n";
    let autoload = "<?php\nrequire_once __DIR__ . '/loader.php';\nreturn 1;\n";
    let use_it = "Loader::load();\necho (new Loaded)->hi(), \"\\n\";\n";
    let after_branch = format!("<?php\nif ($argc > 1) {{ require __DIR__ . '/autoload.php'; }}\nvar_dump(class_exists('Loader', false), class_exists('Loaded', false));\nrequire __DIR__ . '/autoload.php';\nvar_dump(class_exists('Loader', false), class_exists('Loaded', false));\n{use_it}var_dump(class_exists('Loaded', false));\n");
    let both_arms = format!("<?php\nif ($argc > 1) {{ require_once __DIR__ . '/autoload.php'; }} else {{ require_once __DIR__ . '/autoload.php'; }}\n{use_it}");
    let returned = format!("<?php\nif ($argc > 1) {{ echo require __DIR__ . '/unit.php', \"\\n\"; }} else {{ echo require __DIR__ . '/unit.php', \"\\n\"; }}\necho require __DIR__ . '/unit.php', \"\\n\";\n{use_it}");
    let never_called = "<?php\nif ($argc > 1) { require __DIR__ . '/autoload.php'; }\nrequire __DIR__ . '/autoload.php';\nvar_dump(class_exists('Loaded', false));\nif ($argc > 2) { Loader::load(); }\nvar_dump(class_exists('Loaded', false));\n";
    let functions = "<?php\nif ($argc > 1) { require_once __DIR__ . '/once.php'; }\nvar_dump(function_exists('helper'), class_exists('H', false));\nrequire_once __DIR__ . '/once.php';\nvar_dump(function_exists('helper'), class_exists('H', false));\necho helper(), \"\\n\";\n";
    let variants = "<?php\nif ($argc > 5) { require __DIR__ . '/pick.php'; }\nrequire __DIR__ . '/pick.php';\necho side(), \"\\n\";\n";
    for (case, main) in [
        ("after_branch", after_branch.as_str()),
        ("both_arms", both_arms.as_str()),
        ("returned", returned.as_str()),
        ("never_called", never_called),
        ("functions", functions),
        ("variants", variants),
    ] {
        let dir = make_test_dir(&format!("once_{case}"));
        let files = [
            ("loader.php", loader),
            ("Loaded.php", loaded),
            ("autoload.php", autoload),
            ("unit.php", "<?php\nrequire_once __DIR__ . '/loader.php';\necho \"run\\n\";\nreturn 'val';\n"),
            ("once.php", "<?php\nrequire_once __DIR__ . '/fns.php';\necho \"once\\n\";\nreturn 2;\n"),
            ("fns.php", "<?php\nfunction helper() { return 'helper'; }\nclass H {}\n"),
            ("left.php", "<?php\nfunction side() { return 'left'; }\n"),
            ("right.php", "<?php\nfunction side() { return 'right'; }\n"),
            ("pick.php", "<?php\nif (getenv('SIDE') === 'right') { require_once __DIR__ . '/right.php'; } else { require_once __DIR__ . '/left.php'; }\n"),
            ("main.php", main),
        ];
        for (name, source) in files {
            fs::write(dir.join(name), source).unwrap();
        }
        assert_listed_output_matches_php(&dir, &[]);
    }
}

/// A `config/preload.php` that requires the generated preload under `if (file_exists(…))`, as
/// Symfony's does: the guard is decided at build time, the generated script is followed like a
/// preload script, and a file it shares with the program is declared once. A missing generated
/// script runs the other arm, or preloads nothing.
#[test]
fn no_interpreter_preload_wrapper_follows_the_generated_preload_behind_file_exists() {
    let dir = make_test_dir("preload_wrapper");
    for sub in ["config", "var/cache/prod/C", "vendor/composer"] {
        fs::create_dir_all(dir.join(sub)).unwrap();
    }
    let generated = "var/cache/prod/App.preload.php";
    let files = [
        (
            "config/preload.php",
            "<?php\nif (file_exists(dirname(__DIR__) . '/var/cache/prod/App.preload.php')) {\n    require dirname(__DIR__) . '/var/cache/prod/App.preload.php';\n} else {\n    require dirname(__DIR__) . '/fallback.php';\n}\n",
        ),
        (
            generated,
            "<?php\nif (in_array(PHP_SAPI, ['nothing'], true)) {\n    return;\n}\nrequire dirname(__DIR__, 3) . '/vendor/autoload.php';\nrequire __DIR__ . '/C/Service.php';\n$classes = [];\n$classes[] = 'Composer\\Autoload\\ClassLoader';\n",
        ),
        (
            "vendor/autoload.php",
            "<?php\nrequire_once __DIR__ . '/composer/ClassLoader.php';\nreturn new \\Composer\\Autoload\\ClassLoader();\n",
        ),
        (
            "vendor/composer/ClassLoader.php",
            "<?php\nnamespace Composer\\Autoload;\nclass ClassLoader { public function name(): string { return 'loader'; } }\n",
        ),
        ("var/cache/prod/C/Service.php", "<?php\nclass Service { public function name(): string { return 'service'; } }\n"),
        ("fallback.php", "<?php\nclass Fallback {}\n"),
        (
            "main.php",
            "<?php\n$loader = require __DIR__ . '/vendor/autoload.php';\necho $loader->name(), \"\\n\";\nvar_dump(class_exists('Service'), class_exists('Fallback'));\n",
        ),
        (
            "elephc.toml",
            "[ini]\n\"opcache.enable_cli\" = true\n\"opcache.preload\" = \"config/preload.php\"\n",
        ),
    ];
    for (name, source) in files {
        fs::write(dir.join(name), source).unwrap();
    }
    for present in [true, false] {
        if !present {
            fs::remove_file(dir.join(generated)).unwrap();
        }
        compile_ok(&dir, &[]);
        let ours = Command::new(dir.join("main")).current_dir(&dir).output().unwrap();
        let php = Command::new("php")
            .args(["-n", "-d", "display_errors=stderr", "-d", "opcache.enable_cli=1", "-d"])
            .arg(format!("opcache.preload={}", dir.join("config/preload.php").display()))
            .arg(dir.join("main.php"))
            .current_dir(&dir)
            .output()
            .expect("php must be installed to pin the reference behaviour");
        assert_eq!(text(&ours.stdout), text(&php.stdout), "generated preload present: {present}: {}", text(&ours.stderr));
    }
}

/// An absent and an empty list leave the generated assembly byte-identical.
#[test]
fn no_interpreter_empty_include_list_changes_no_assembly() {
    let dir = make_test_dir("list_empty");
    fs::write(dir.join("main.php"), "<?php\nfunction f(int $n): int { return $n * 2; }\necho f($argc), \"\\n\";\n").unwrap();
    let mut listings = Vec::new();
    for manifest in [None, Some("[build]\n"), Some("[build]\ninclude = []\n")] {
        if let Some(manifest) = manifest {
            fs::write(dir.join("elephc.toml"), manifest).unwrap();
        }
        compile_ok(&dir, &["--emit-asm"]);
        listings.push(fs::read(dir.join("main.s")).unwrap());
    }
    assert!(listings[0] == listings[1] && listings[0] == listings[2], "assembly differs");
}

/// `new $n` whose name is a constant an arrow function captured still calls the autoloaders.
#[test]
fn test_a_constant_class_name_captured_by_an_arrow_function_autoloads() {
    let out = run_files(
        "constant_class_name_capture",
        &[
            ("main.php", r#"<?php
spl_autoload_register(function ($c) {
    echo "load $c\n";
    if ($c === "Child") require __DIR__ . "/src/Child.php";
    if ($c === "Base") require __DIR__ . "/src/Base.php";
});
$n = "Child";
$f = fn() => (new $n)->hi();
echo $f(), "\n";
"#),
            ("src/Child.php", r#"<?php
class Child extends Base { public function hi() { return "hi"; } }
"#),
            ("src/Base.php", r#"<?php
class Base {}
"#),
        ],
    );
    assert_eq!(out, "load Child\nload Base\nhi\n");
}

/// The autoload fixture of the startup tests: a project class (compiled as a root) extends the
/// library parent, and names the library child only inside a method. The child is referenced,
/// the parent is compiled with the project class, and no loader is registered at startup.
const EAGER_CHILD_FILES: &[(&str, &str)] = &[
    ("composer.json", r#"{"autoload":{"psr-4":{"App\\":"src/","Lib\\":"vendor/lib/"}}}"#),
    ("autoload.php", r#"<?php
spl_autoload_register(function (string $c): void {
    echo "<$c>";
    [$root, $name] = explode('\\', $c);
    require __DIR__ . ($root === 'App' ? '/src/' : '/vendor/lib/') . $name . '.php';
});
"#),
    ("vendor/lib/Stub.php", "<?php\nnamespace Lib;\nclass Stub { }\n"),
    ("vendor/lib/Link.php", "<?php\nnamespace Lib;\nclass Link extends Stub { public function hi(): string { return 'link'; } }\n"),
    ("src/Uses.php", "<?php\nnamespace App;\nclass Uses extends \\Lib\\Stub { public function make(): object { return new \\Lib\\Link(); } }\n"),
];

/// A class declared at startup has its parent declared first, never asked of a loader: none is
/// registered yet, and the program died with `Class "Lib\Stub" not found` before its first line.
#[test]
fn test_a_startup_declared_child_does_not_ask_loaders_for_its_parent() {
    let mut files = EAGER_CHILD_FILES.to_vec();
    files.push(("main.php", "<?php\necho \"start\\n\";\nrequire __DIR__ . '/autoload.php';\necho \"done\\n\";\n"));
    let out = run_files("a_startup_declared_child_does_not_ask_loaders", &files);
    assert_eq!(out, "start\ndone\n");
}

/// A preload that compiles a child before its parent declares both, without any loader.
#[test]
fn test_a_preload_declares_a_child_compiled_before_its_parent() {
    assert_preload_declares_both("a_preload_declares_a_child_compiled_before_its_parent", "Link", "Stub");
}

/// The other order declares both as well.
#[test]
fn test_a_preload_declares_a_child_compiled_after_its_parent() {
    assert_preload_declares_both("a_preload_declares_a_child_compiled_after_its_parent", "Stub", "Link");
}

/// Preloads the two `Lib` files in the given order and checks both classes exist at startup.
fn assert_preload_declares_both(name: &str, first: &str, second: &str) {
    let dir = make_test_dir(name);
    let preload_script = format!(
        "<?php\nopcache_compile_file(__DIR__ . '/vendor/lib/{first}.php');\nopcache_compile_file(__DIR__ . '/vendor/lib/{second}.php');\n"
    );
    let main = r#"<?php
echo "start\n";
var_dump(class_exists('Lib\\Link', false), class_exists('Lib\\Stub', false));
require __DIR__ . '/autoload.php';
echo (new Lib\Link())->hi(), "\n";
"#;
    for (path, body) in EAGER_CHILD_FILES.iter().copied().chain([("pre.php", preload_script.as_str()), ("main.php", main)]) {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    let preload = format!("opcache.preload={}", dir.join("pre.php").display());
    compile_ok(&dir, &["--ini", "opcache.enable_cli=1", "--ini", &preload]);
    assert_eq!(text(&run(&dir).stdout), "start\nbool(true)\nbool(true)\nlink\n");
}

/// Compiles `files` with `preload_script` as `opcache.preload`, when there is one, and returns
/// what the program prints.
fn run_startup(name: &str, files: &[(&str, &str)], preload_script: Option<&str>) -> String {
    let dir = make_test_dir(name);
    let mut files = files.to_vec();
    files.extend(preload_script.map(|body| ("pre/pre.php", body)));
    for (path, body) in files {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    let preload = format!("opcache.preload={}", dir.join("pre/pre.php").display());
    let flags: &[&str] = match preload_script {
        Some(_) => &["--ini", "opcache.enable_cli=1", "--ini", &preload],
        None => &[],
    };
    compile_ok(&dir, flags);
    text(&run(&dir).stdout)
}

/// An interface only the preload's `$classes[] = '…'` list names, under a CLI SAPI where the
/// script returns before it declares anything: it does not exist until the loader includes its
/// file, and exists afterwards. Its activation event used to be dropped, so Symfony's
/// `DebugClassLoader` refused `HttpClientInterface` as missing from its own file.
#[test]
fn test_a_class_the_preload_list_names_is_declared_by_its_include() {
    let mut files = STARTUP_FILES.to_vec();
    files.retain(|(path, _)| *path != "main.php");
    files.extend([
        ("src/Face.php", "<?php\nnamespace App;\ninterface Face { const K = 1; }\n"),
        ("main.php", "<?php\nrequire __DIR__ . '/autoload.php';\n$n = $argc > 0 ? 'App\\Face' : 'x';\nvar_dump(interface_exists($n, false));\nvar_dump(interface_exists($n));\nvar_dump(interface_exists($n, false));\n"),
    ]);
    let preload = "<?php\nif (in_array(PHP_SAPI, ['cli', 'phpdbg', 'embed'], true)) { return; }\nrequire __DIR__ . '/../autoload.php';\n$classes = [];\n$classes[] = 'App\\Face';\nforeach ($classes as $c) { interface_exists($c); }\n";
    assert_eq!(
        run_startup("preload_list_interface", &files, Some(preload)),
        "bool(false)\n<App\\Face>bool(true)\nbool(true)\n"
    );
}

/// The composer layout and echoing loader of the startup tests.
const STARTUP_FILES: &[(&str, &str)] = &[
    ("composer.json", r#"{"autoload":{"psr-4":{"App\\":"src/","Lib\\":"vendor/lib/"}}}"#),
    ("autoload.php", r#"<?php
spl_autoload_register(function (string $c): void {
    echo "<$c>";
    [$root, $name] = explode('\\', $c);
    require __DIR__ . ($root === 'App' ? '/src/' : '/vendor/lib/') . $name . '.php';
});
"#),
    ("main.php", "<?php\necho \"start\\n\";\nrequire __DIR__ . '/autoload.php';\necho \"done\\n\";\n"),
];

/// Every ancestor of a startup class is declared before it, however far up the chain.
#[test]
fn test_startup_declares_a_chain_of_four_from_the_top() {
    let mut files = STARTUP_FILES.to_vec();
    files.extend([
        ("vendor/lib/D.php", "<?php\nnamespace Lib;\nclass D { }\n"),
        ("vendor/lib/C.php", "<?php\nnamespace Lib;\nclass C extends D { }\n"),
        ("vendor/lib/B.php", "<?php\nnamespace Lib;\nclass B extends C { }\n"),
        ("vendor/lib/A.php", "<?php\nnamespace Lib;\nclass A extends B { }\n"),
        ("src/Uses.php", "<?php\nnamespace App;\nclass Uses extends \\Lib\\B { public function make(): object { return new \\Lib\\A(); } }\n"),
    ]);
    assert_eq!(run_startup("startup_chain_of_four", &files, None), "start\ndone\n");
}

/// The interface and the trait a startup class names are declared before it.
#[test]
fn test_startup_declares_the_trait_and_interface_of_a_class_first() {
    let mut files = STARTUP_FILES.to_vec();
    files.extend([
        ("vendor/lib/Face.php", "<?php\nnamespace Lib;\ninterface Face { }\n"),
        ("vendor/lib/Part.php", "<?php\nnamespace Lib;\ntrait Part { }\n"),
        ("vendor/lib/Link.php", "<?php\nnamespace Lib;\nclass Link implements Face { use Part; }\n"),
        ("src/Uses.php", "<?php\nnamespace App;\nclass Uses implements \\Lib\\Face { use \\Lib\\Part; public function make(): object { return new \\Lib\\Link(); } }\n"),
    ]);
    assert_eq!(run_startup("startup_trait_and_interface", &files, None), "start\ndone\n");
}

/// A parent the preload script brought is declared before a child the autoload pass spliced.
#[test]
fn test_startup_orders_a_preloaded_parent_before_a_spliced_child() {
    let mut files = STARTUP_FILES.to_vec();
    files.extend([
        ("vendor/lib/Stub.php", "<?php\nnamespace Lib;\nclass Stub { }\n"),
        ("vendor/lib/Link.php", "<?php\nnamespace Lib;\nclass Link extends Stub { }\n"),
        ("src/Uses.php", "<?php\nnamespace App;\nclass Uses { public function make(): object { return new \\Lib\\Link(); } }\n"),
    ]);
    let preload = "<?php\nopcache_compile_file(__DIR__ . '/../vendor/lib/Stub.php');\n";
    assert_eq!(run_startup("startup_preloaded_parent", &files, Some(preload)), "start\ndone\n");
}

/// A child the preload script brought finds a parent only the autoload pass would splice.
#[test]
fn test_startup_orders_a_spliced_parent_before_a_preloaded_child() {
    let mut files = STARTUP_FILES.to_vec();
    files.extend([
        ("vendor/lib/Stub.php", "<?php\nnamespace Lib;\nclass Stub { }\n"),
        ("vendor/lib/Link.php", "<?php\nnamespace Lib;\nclass Link extends Stub { }\n"),
        ("src/Uses.php", "<?php\nnamespace App;\nclass Uses extends \\Lib\\Stub { }\n"),
    ]);
    let preload = "<?php\nrequire __DIR__ . '/../vendor/lib/Link.php';\n";
    assert_eq!(run_startup("startup_preloaded_child", &files, Some(preload)), "start\ndone\n");
}

/// The skeleton's shape: the preload script runs a file of its cache that builds a child only the
/// autoload pass splices, then requires the parent. The program died before its first line with
/// `Class "Lib\Base" not found`.
#[test]
fn test_startup_orders_a_later_preload_parent_before_a_child_of_a_cache_file() {
    let mut files = STARTUP_FILES.to_vec();
    files.retain(|(path, _)| *path != "main.php");
    files.extend([
        ("vendor/lib/Face.php", "<?php\nnamespace Lib;\ninterface Face { public function hi(): string; }\n"),
        ("vendor/lib/Base.php", "<?php\nnamespace Lib;\nabstract class Base implements Face { public function hi(): string { return static::class; } }\n"),
        ("vendor/lib/Sandbox.php", "<?php\nnamespace Lib;\nfinal class Sandbox extends Base { }\n"),
        ("src/Uses.php", "<?php\nnamespace App;\nclass Uses extends \\Lib\\Base { }\n"),
        ("pre/cache/get.php", "<?php\nreturn new \\Lib\\Sandbox();\n"),
        ("main.php", "<?php\necho \"start\\n\";\nrequire __DIR__ . '/autoload.php';\necho (new \\Lib\\Sandbox())->hi(), \"\\n\";\n"),
    ]);
    let preload = "<?php\nrequire __DIR__ . '/../autoload.php';\nrequire __DIR__ . '/cache/get.php';\nrequire __DIR__ . '/../vendor/lib/Base.php';\n";
    assert_eq!(run_startup("startup_later_preload_parent", &files, Some(preload)), "start\nLib\\Sandbox\n");
}

/// A file of three classes, two of which no loader can find by name, whose parents are also
/// required by a function body: symfony's `MergeExtensionConfigurationPass.php`. The secondary
/// classes stayed lazy and died with `Class "App\B" not found`.
#[test]
fn test_startup_declares_the_secondary_classes_of_a_file() {
    let mut files = STARTUP_FILES.to_vec();
    files.retain(|(path, _)| *path != "main.php" && !path.starts_with("src/"));
    files.extend([
        ("src/P1.php", "<?php\nnamespace App;\nclass P1 { public function hi(): string { return static::class; } }\n"),
        ("src/P2.php", "<?php\nnamespace App;\nclass P2 extends P1 { }\n"),
        ("src/A.php", "<?php\nnamespace App;\nclass A { public function go(): string { return (new B())->hi() . ' ' . (new C())->hi(); } }\nclass B extends P1 { }\nclass C extends P2 { }\n"),
        ("main.php", "<?php\necho \"start\\n\";\nrequire __DIR__ . '/autoload.php';\nfunction boot(): void { require_once __DIR__ . '/src/P1.php'; }\nif (getenv('NEVER')) { boot(); }\necho (new \\App\\A())->go(), \"\\n\";\necho class_exists(\\App\\C::class, false) ? \"declared\\n\" : \"missing\\n\";\n"),
    ]);
    let expected = "start\nApp\\B App\\C\ndeclared\n";
    assert_eq!(run_startup("startup_secondary_classes", &files, None), expected);
    let preload = "<?php\nrequire __DIR__ . '/../autoload.php';\nrequire __DIR__ . '/../src/A.php';\n";
    assert_eq!(run_startup("startup_secondary_classes_preloaded", &files, Some(preload)), expected);
}

/// A gradual-array helper named only by an autoloaded file is declared although the entry program
/// already needed another one: the Symfony Demo's dev `--web` build lowered Monolog's
/// `pcntl_sigprocmask(SIG_SETMASK, $oldset)` into itself until memory ran out. Run through the
/// real binary: the two injection rounds are the pipeline's.
#[test]
fn autoloaded_file_adds_its_gradual_array_helper() {
    let dir = make_test_dir("cw_late_gradual_helper");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"classmap":["src/"]}}"#).unwrap();
    fs::write(dir.join("src/Signals.php"), r#"<?php
namespace App;

class Signals
{
    public function restore(mixed $set): void
    {
        pcntl_sigprocmask(SIG_SETMASK, $set);
        echo "restored\n";
    }
}
"#).unwrap();
    fs::write(dir.join("main.php"), r#"<?php
$values = [3, 1, 2];
usort($values, fn ($a, $b) => $a <=> $b);
echo implode(',', $values), "\n";
(new App\Signals())->restore([]);
"#).unwrap();
    let output = compile(&dir, &[]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&run(&dir).stdout), "1,2,3\nrestored\n");
}

/// The include table holds what the data files contain, not when they were written: two builds of
/// the same sources under other modification times emit the same assembly, and a copy made after
/// the build (the same bytes, a new time) still runs the compiled value.
#[test]
fn no_interpreter_data_file_times_do_not_reach_the_binary() {
    let dir = make_test_dir("cw_data_times");
    fs::create_dir_all(dir.join("vault")).unwrap();
    let list = dir.join("vault/list.php");
    let write_at = |seconds: u64| {
        fs::write(&list, "<?php\nreturn ['A' => null];\n").unwrap();
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        fs::File::options().write(true).open(&list).unwrap().set_modified(time).unwrap();
    };
    fs::write(
        dir.join("main.php"),
        "<?php\nfunction load(string $n): mixed { return include __DIR__.'/vault/'.$n.'.php'; }\necho json_encode(load('list')), \"\\n\";\n",
    )
    .unwrap();
    let assembly = |seconds| {
        write_at(seconds);
        compile_ok(&dir, &["@never-link-interpreter", "--emit-asm"]);
        fs::read_to_string(dir.join("main.s")).unwrap()
    };
    let first = assembly(1_000);
    assert!(first.contains("__rt_data_include_"), "the data file is compared at its include");
    assert!(first == assembly(2_000), "a modification time reached the assembly");
    compile_ok(&dir, &["@never-link-interpreter"]);
    write_at(3_000);
    assert_eq!(text(&run(&dir).stdout), "{\"A\":null}\n");
}

/// A cache entry first written at run time is read back as php reads it: engine constants, class
/// constants and enum cases, and the object and call the program itself writes around a value.
/// Another function or class body in such a file is refused, and reading it again leaks nothing.
#[test]
fn no_interpreter_reads_back_the_objects_a_program_writes() {
    let dir = make_test_dir("deferred_data_files");
    fs::create_dir_all(dir.join("cache")).unwrap();
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::write(
        dir.join("vendor/acme/Pool.php"),
        r#"<?php
namespace Acme;
interface Cached { public function getValue(): mixed; }
enum Suit: string { case H = 'h'; case S = 's'; }
class Opt { const LIST = [1, 2]; }
class Point { public int $n = 0; public function __construct(public int $x, public array $tags = []) {} }
function make(array $d): mixed { $o = new Point($d['x'], $d['tags'] ?? []); $o->n = ++Pool::$made; return $o; }
class Pool {
    public static int $made = 0;
    public function __construct(private string $dir) {}
    public function save(string $k, string $v, bool $object): void {
        $e = 'PHP_INT_MAX';
        $v = $object
            ? "return [{$e}, new class() implements \\" . Cached::class . " { public function getValue(): mixed { return {$v}; } }];"
            : "return [{$e}, {$v}];";
        file_put_contents($this->dir . '/' . $k . '.php', "<?php //{$k}\n\n{$v}\n");
    }
    public static function call(string $a): string { return '\Acme\make(' . $a . ')'; }
    public function load(string $k): mixed {
        $r = @include $this->dir . '/' . $k . '.php';
        if (!is_array($r)) { return 'MISS'; }
        [$e, $v] = $r;
        if ($e !== PHP_INT_MAX) { return 'EXPIRED'; }
        return $v instanceof Cached ? [$v->getValue(), $v->getValue()] : $v;
    }
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
require __DIR__ . '/vendor/acme/Pool.php';
use Acme\Pool;
$p = new Pool(__DIR__ . '/cache');
$p->save('s', "'text'", false);
$p->save('a', "['k' => [1.5, -9223372036854775807-1, INF, null]]", false);
$p->save('e', "['k' => \\Acme\\Suit::H, 'l' => [\\Acme\\Opt::LIST, 3]]", false);
$p->save('o', Pool::call("['x' => 4, 'tags' => ['a', \\Acme\\Suit::S]]"), true);
$p->save('n', "'N;'", true);
$p->save('q', '[' . Pool::call("['x' => 7]") . ", 'z' => " . Pool::call("['x' => 8]") . ']', true);
foreach (['s', 'a', 'e', 'o', 'n', 'q', 'none'] as $k) { echo $k, ': '; print_r($p->load($k)); echo "\n"; }
$p->save('bad', "\\Acme\\Opt::NOPE", false);
try { $p->load('bad'); } catch (\Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
for ($i = 0, $before = 0; $i < 400; $i++) {
    foreach (['o', 'q', 'e'] as $k) { $p->load($k); }
    if ($i === 50) { $before = memory_get_usage(); }
}
echo "---\n", memory_get_usage() - $before, "\n";
$p->save('code', "\\strtoupper('x')", true);
echo $p->load('code'), "\n";
"#,
    )
    .unwrap();
    compile_ok(&dir, &[]);
    assert!(!links_interpreter(&dir));
    let ours = text(&run(&dir).stdout);
    let php = Command::new("php").arg("-n").arg(dir.join("main.php")).output().expect("php is the reference");
    let theirs = text(&php.stdout);
    let (read, refused) = ours.split_once("---\n").unwrap_or_else(|| panic!("{ours}"));
    assert_eq!(Some(read), theirs.split_once("---\n").map(|(before, _)| before));
    assert!(read.contains("[tags] => Array"), "{read}");
    assert_eq!(refused, "0\nMISS\n");
}

/// A `[build] include` file whose top level aliases the class it returns an instance of
/// (Symfony's dumped container) is compiled once with its variant, and its computed includes are
/// left to the units. The alias then names the class for `new $name` and reflection too.
#[test]
fn no_interpreter_build_include_file_aliases_its_class() {
    let dir = make_test_dir("build_include_alias");
    fs::create_dir_all(dir.join("var/CX")).unwrap();
    fs::create_dir_all(dir.join("vendor/acme")).unwrap();
    fs::write(
        dir.join("vendor/acme/Boot.php"),
        "<?php\nclass Boot {\n    public function __construct(private string $dir) {}\n    public function boot() { $f = $this->dir . '/K.php'; return include $f; }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("var/K.php"),
        r#"<?php
if (\class_exists(\CX\K::class, false)) {
    // no-op
} elseif (!include __DIR__.'/CX/K.php') {
    return;
}
if (!\class_exists(K::class, false)) {
    \class_alias(\CX\K::class, K::class, false);
}
return new \CX\K(['id' => 1], __DIR__.\DIRECTORY_SEPARATOR.'CX');
"#,
    )
    .unwrap();
    fs::write(
        dir.join("var/CX/K.php"),
        "<?php\nnamespace CX;\nclass K {\n    public function __construct(public array $p, public string $dir = '') {}\n    public function load(string $f) { return require $this->dir . '/' . $f; }\n}\nreturn true;\n",
    )
    .unwrap();
    fs::write(dir.join("var/CX/part.php"), "<?php\nreturn 'part';\n").unwrap();
    fs::write(
        dir.join("main.php"),
        r#"<?php
require __DIR__ . '/vendor/acme/Boot.php';
$k = (new Boot(__DIR__ . '/var'))->boot();
var_dump(get_class($k), $k->p, $k->load('part.php'), class_exists('K', false), $k instanceof K, (new ReflectionObject($k))->getFileName());
$n = $argc > 0 ? 'K' : 'Z';
var_dump((new $n(['id' => 2]))->p, (new ReflectionClass($n))->getName(), (new ReflectionClass($n))->newInstance([3])->p);
"#,
    )
    .unwrap();
    fs::write(dir.join("elephc.toml"), "[build]\ninclude = [\"var\"]\n").unwrap();
    compile_ok(&dir, &[]);
    assert!(!links_interpreter(&dir));
    let php = Command::new("php").arg("-n").arg(dir.join("main.php")).output().expect("php is the reference");
    assert_eq!(text(&run(&dir).stdout), text(&php.stdout));
}
