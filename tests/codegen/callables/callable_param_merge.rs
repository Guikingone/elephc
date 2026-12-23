//! Purpose:
//! Integration tests for the record the checker keeps for a `callable` parameter. The record was
//! last-writer-wins per (function, parameter), so `$f()` inside a function was typed by the LAST
//! closure any caller passed and every other caller's result was coerced to that type: a
//! `string|false` closure printed `true` after a `bool` one was bound to the same helper.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected values are real `php` 8.5 output for the same fixtures.
//! - Runtime values come from `$argc`, so constant folding cannot hollow a probe.
//! - The last two tests pin the other direction: callers that agree keep the typed path, and
//!   the invocation of a callback that every caller types identically stays unboxed in EIR.

use crate::support::*;

/// The reported shape: four helpers fed closures of different result types.
#[test]
fn test_callable_parameter_result_follows_each_callers_closure() {
    let out = compile_and_run(
        r#"<?php
function sf(int $n): string|false { return $n > 100 ? false : "TEXT"; }
function isf(int $n): int|false { return $n > 100 ? false : 42; }
function b(int $n): bool { return $n > 100; }
function show(string $label, callable $f): void { $r = $f(); echo $label, ": ", var_export($r, true), "\n"; }
function show2(string $label, callable $f): void { $r = $f(); echo $label, ": ", var_export($r, true), "\n"; }
function show3(string $label, callable $f): void { $r = $f(); echo $label, ": ", var_export($r, true), "\n"; }
function show4(string $label, callable $f): void { $r = $f(); echo $label, ": ", var_export($r, true), "\n"; }
show("string|false", fn() => sf($argc));
show("bool", fn() => b($argc));
show2("int|false", fn() => isf($argc));
show2("bool", fn() => b($argc));
show3("string", fn() => "plain");
show3("bool", fn() => b($argc));
show4("string|false first", fn() => sf($argc));
show4("string", fn() => "plain");
show4("int", fn() => 7);
"#,
    );
    assert_eq!(
        out,
        "string|false: 'TEXT'\nbool: false\nint|false: 42\nbool: false\nstring: 'plain'\nbool: false\nstring|false first: 'TEXT'\nstring: 'plain'\nint: 7\n"
    );
}

/// Callbacks that take a different number of parameters share one invocation site.
#[test]
fn test_callable_parameter_callbacks_with_different_arity() {
    let out = compile_and_run(
        r#"<?php
function run(callable $f): void { echo $f(1), "|", $f(2), "\n"; }
run(fn($a) => $a + $argc);
run(fn($a, $b = 10) => $a * $b + $argc);
run(fn(...$xs) => count($xs) + $argc);
"#,
    );
    assert_eq!(out, "2|3\n11|21\n2|2\n");
}

/// A by-reference callback and a by-value one reach the same parameter.
#[test]
fn test_callable_parameter_callbacks_disagreeing_on_by_reference() {
    let out = compile_and_run(
        r#"<?php
function twice(callable $f, int $seed): int { $v = $seed; $f($v); $f($v); return $v; }
echo twice(function (&$n) { $n += 10; }, $argc), "\n";
echo twice(function ($n) { $n += 10; return $n; }, $argc), "\n";
"#,
    );
    assert_eq!(out, "21\n1\n");
}

/// A method's callable parameter receives closures of different result types.
#[test]
fn test_method_callable_parameter_with_disagreeing_callbacks() {
    let out = compile_and_run(
        r#"<?php
class Box {
    public function apply(callable $f): void { $r = $f(); echo var_export($r, true), "\n"; }
}
function sf(int $n): string|false { return $n > 100 ? false : "TEXT"; }
function b(int $n): bool { return $n > 100; }
$o = new Box();
$o->apply(fn() => sf($argc));
$o->apply(fn() => b($argc));
$o->apply(fn() => 3.5);
"#,
    );
    assert_eq!(out, "'TEXT'\nfalse\n3.5\n");
}

/// Closures stored in variables first, then passed: the variable's own record must not leak.
#[test]
fn test_closures_stored_in_variables_then_passed_to_one_helper() {
    let out = compile_and_run(
        r#"<?php
function sf(int $n): string|false { return $n > 100 ? false : "TEXT"; }
function b(int $n): bool { return $n > 100; }
function show(callable $f): void { $r = $f(); echo var_export($r, true), "\n"; }
$s = fn() => sf($argc);
$t = fn() => b($argc);
show($s);
show($t);
show($s);
"#,
    );
    assert_eq!(out, "'TEXT'\nfalse\n'TEXT'\n");
}

/// A callable parameter forwarded to a second function inherits every caller of the first.
#[test]
fn test_callable_parameter_forwarded_to_a_second_function() {
    let out = compile_and_run(
        r#"<?php
function sf(int $n): string|false { return $n > 100 ? false : "TEXT"; }
function b(int $n): bool { return $n > 100; }
function inner(callable $f): void { $r = $f(); echo var_export($r, true), "\n"; }
function outer(callable $f): void { inner($f); }
outer(fn() => sf($argc));
outer(fn() => b($argc));
inner(fn() => 12);
"#,
    );
    assert_eq!(out, "'TEXT'\nfalse\n12\n");
}

/// A function also reached through `call_user_func` and a first-class callable has callers
/// the checker cannot enumerate, so one visible call site proves nothing.
#[test]
fn test_function_also_called_through_call_user_func_and_first_class_callable() {
    let out = compile_and_run(
        r#"<?php
function sf(int $n): string|false { return $n > 100 ? false : "TEXT"; }
function b(int $n): bool { return $n > 100; }
function show(callable $f): void { $r = $f(); echo var_export($r, true), "\n"; }
show(fn() => sf($argc));
call_user_func('show', fn() => b($argc));
$g = show(...);
$g(fn() => 2.5);
"#,
    );
    assert_eq!(out, "'TEXT'\nfalse\n2.5\n");
}

/// Callers that agree on the contract keep the typed path and still answer correctly.
#[test]
fn test_callable_parameter_callbacks_that_agree_stay_correct() {
    let out = compile_and_run(
        r#"<?php
function sf(int $n): string|false { return $n > 100 ? false : "TEXT"; }
function show(callable $f): void { $r = $f(); echo var_export($r, true), "\n"; }
function show2(callable $f): void { $r = $f(); echo var_export($r, true), "\n"; }
show(fn() => sf($argc));
show(fn() => sf($argc + 1));
show2(fn() => sf($argc));
show2(fn() => sf($argc));
"#,
    );
    assert_eq!(out, "'TEXT'\n'TEXT'\n'TEXT'\n'TEXT'\n");
}

/// A function returning `$f($s)` is retyped when a later caller binds a different callback by name.
#[test]
fn test_returned_callable_result_follows_the_callback_bound_by_name() {
    let out = compile_and_run(
        r#"<?php
function e2(callable $f, string $s) { return $f($s); }
var_dump(e2('strlen', "abc"));
var_dump(e2('strtoupper', "abc"));
function u2(callable $f, $s) { return $f($s); }
var_dump(u2('strlen', "abc"));
var_dump(u2('strtoupper', "abc"));
var_dump(u2(fn($x) => $x . "!", "abc"));
"#,
    );
    assert_eq!(out, "int(3)\nstring(3) \"ABC\"\nint(3)\nstring(3) \"ABC\"\nstring(4) \"abc!\"\n");
}

/// The callable result stored in a local, an array, or a returned closure is mixed too.
#[test]
fn test_stored_then_returned_callable_result_follows_each_callback() {
    let out = compile_and_run(
        r#"<?php
function viaLocal(callable $f, $s) { $r = $f($s); return $r; }
function viaArray(callable $f, $s) { $a = [$f($s)]; return $a[0]; }
var_dump(viaLocal('strlen', "abc"));
var_dump(viaLocal('strtoupper', "abc"));
var_dump(viaArray('strlen', "abc"));
var_dump(viaArray('strtoupper', "abc"));
$c = function (callable $f, $s) { return $f($s); };
var_dump($c('strlen', "abc"));
var_dump($c('strtoupper', "abc"));
$d = fn(callable $f, $s) => $f($s);
var_dump($d('strlen', "abc"));
var_dump($d('strtoupper', "abc"));
"#,
    );
    assert_eq!(
        out,
        "int(3)\nstring(3) \"ABC\"\nint(3)\nstring(3) \"ABC\"\nint(3)\nstring(3) \"ABC\"\nint(3)\nstring(3) \"ABC\"\n"
    );
}

/// A function called from a literal `eval` fragment receives a callback nothing else sees.
#[test]
fn test_function_called_from_a_literal_eval_fragment() {
    let out = compile_and_run(
        r#"<?php
function ev(callable $f): void { $r = $f(); echo var_export($r, true), "\n"; }
ev(fn() => 7);
eval('ev("pi");');
"#,
    );
    assert_eq!(out, "7\n3.141592653589793\n");
}

/// `eval($source)` of a local assigned once to a literal (a string or a nowdoc) compiles inline,
/// at the program level and inside a function, with no interpreter linked.
#[test]
fn test_eval_of_a_single_assignment_literal_local_compiles_without_the_interpreter() {
    let out = compile_and_run(
        r#"<?php
$code = <<<'PHPCODE'
echo "top:", 1 + 2, "\n";
PHPCODE;
eval($code);
function inside(): int {
    $source = 'return 40 + 2;';
    $v = eval($source);
    return $v;
}
echo inside(), "\n";
"#,
    );
    assert_eq!(out, "top:3\n42\n");
}

/// A local that is assigned twice, or touched by anything but its assignment and `eval`, is not
/// proven constant: such an `eval($var)` is not inlined and, without the interpreter, refuses.
#[test]
fn test_eval_of_a_reassigned_local_still_needs_the_interpreter() {
    let refused = std::panic::catch_unwind(|| {
        compile_and_run(
            r#"<?php
$code = 'echo 1;';
if ($argc > 5) { $code = 'echo 2;'; }
eval($code);
"#,
        )
    });
    let payload = refused.expect_err("an eval of a reassigned local must not compile without the interpreter");
    let err = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
        .unwrap_or_default();
    assert!(err.contains("interpreter"), "{err}");
}

/// A literal `eval()` standing inside a larger expression compiles ahead of time, and runs where
/// php runs it: after the operands before it, never hoisted out of an operand that might not be evaluated. A
/// concatenation of literals is a literal source, and a `yield` inside a function the fragment
/// declares does not keep the fragment on the interpreter (`php -n`).
#[test]
fn test_literal_eval_compiles_in_expression_position() {
    let out = compile_and_run(
        r#"<?php
function show($v): string { return "[$v]"; }
function side(string $s): string { echo "<$s>"; return $s; }
echo "a" . eval('return 1;') . "b\n";
echo show(eval('return "arg";')), "\n";
echo side("first") . eval('echo "in"; return "r";'), "\n";
echo show(eval('return ' . '"joined";')), "\n";
echo eval('function inner_gen() { yield 1; yield 2; } $s = 0; foreach (inner_gen() as $v) { $s += $v; } return $s;'), "\n";
if (eval('return 2;') > 1 && true) { echo "cond\n"; }
foreach (eval('return [3, 4];') as $n) { echo $n; }
echo "\n";
"#,
    );
    assert_eq!(out, "a1b\n[arg]\n<first>infirstr\n[joined]\n3\ncond\n34\n");
}

/// An eval in a method call's arguments runs after php read the receiver: reassigning the
/// variable inside it does not change the object called, and a receiver that is no object throws
/// before the eval runs. Arguments of a function, static method or `new` the file declares compile
/// too. The expected output is `php -n`'s.
#[test]
fn test_literal_eval_in_call_arguments_keeps_the_callee_php_resolved() {
    let out = compile_and_run(
        r#"<?php
class A { public function __construct(public string $n) {} public function m($x) { return $this->n . $x; }
    public static function s($x) { return "s" . $x; } }
function f($x) { return "f" . $x; }
$o = new A('first'); $p = new A('second');
echo $o->m(eval('$o = $p; return "!";')), "\n";
echo $o->m(eval('return "?";')), "\n";
function pick(int $k) { if ($k > 5) { return new A('x'); } if ($k > 3) { return false; } return null; }
foreach ([$argc - 1, $argc + 3] as $k) {
    $none = pick($k);
    try { echo $none->m(eval('echo "ran "; return 1;')); } catch (Error $e) { echo $e->getMessage(), "\n"; }
}
echo f(eval('return 1;')), A::s(eval('return 2;')), (new A(eval('return "n";')))->n, strlen(eval('return "abc";')), "\n";
"#,
    );
    assert_eq!(out, "first!\nsecond?\nCall to a member function m() on null\nCall to a member function m() on false\nf1s2n3\n");
}

/// php refuses an unknown function, class or static method before it evaluates the arguments, so
/// an eval is not moved out of the arguments of a target the file does not show to exist.
#[test]
fn test_literal_eval_in_arguments_of_an_unknown_callee_still_needs_the_interpreter() {
    for call in ["nofunc", "Nope::m", "new Nope"] {
        let source = format!("<?php\n{call}(eval('echo \"ran\"; return 1;'));\n");
        let refused = std::panic::catch_unwind(|| compile_and_run(&source));
        assert!(refused.is_err(), "{call} must not compile without the interpreter");
    }
}

/// A literal `eval()` php may skip (`&&`, `||`, `??`, `?:`, a ternary branch) runs only when php
/// runs it, and one under `@` runs with `error_reporting` masked and restored, after a throw too.
/// The expected output is `php -n`'s.
#[test]
fn test_literal_eval_compiles_in_conditional_and_silenced_positions() {
    let out = compile_and_run(
        r#"<?php
function t(string $s, bool $v): bool { echo "[$s]"; return $v; }
$a = t("a", false) && eval('echo "no"; return true;');
$b = t("b", true) && eval('echo "yes"; return true;');
$c = t("c", true) || eval('echo "no"; return false;');
$d = t("d", false) || eval('echo "yes"; return 0;');
var_dump($a, $b, $c, $d);
$x = null;
echo $x ?? eval('echo "eval-null "; return "n";'), "\n";
$y = "set";
echo $y ?? eval('echo "no"; return "n";'), "\n";
$arr = [];
echo $arr["k"] ?? eval('return "miss";'), "\n";
echo $argc > 0 ? eval('return "then";') : eval('echo "no";'), "\n";
echo $argc > 9 ? eval('echo "no";') : eval('return "else";'), "\n";
echo $y ?: eval('echo "no"; return "n";'), " ", 0 ?: eval('return "short";'), "\n";
if ($argc > 9 && eval('echo "no"; return true;')) { echo "bad"; }
if ($argc > 0 && eval('return true;')) { echo "good\n"; }
$n = [];
@eval('echo $n["nope"]; echo "silenced\n";');
$r = @eval('echo $undefined; return 5;');
echo $r, " ", error_reporting(), "\n";
@eval('echo error_reporting(), "\n";');
echo (string) @eval('return 1;') . "|" . (1 + ($argc > 0 ? eval('return 2;') : 0)), "\n";
$z = "p" . (t("e", true) && eval('echo "<in>"; return true;'));
echo $z, "\n";
try { @eval('throw new Exception("boom");'); } catch (Exception $e) { echo $e->getMessage(), " ", error_reporting(), "\n"; }
function f($argc) { return $argc > 0 && eval('return $argc + 1;') ? "in-fn" : "no"; }
echo f($argc), "\n";
"#,
    );
    assert_eq!(out, "[a][b]yes[c][d]yesbool(false)\nbool(true)\nbool(true)\nbool(false)\neval-null n\nset\nmiss\nthen\nelse\nset short\ngood\nsilenced\n5 30719\n4437\n1|3\n[e]<in>p1\nboom 30719\nin-fn\n");
}

/// A `require` of a file that does not exist compiles; php's warning and catchable `Error` come
/// when it runs, and a `require` that never runs never fails (`php -n`).
#[test]
fn test_missing_literal_require_fails_when_it_runs() {
    let out = compile_and_run_capture_raw(
        r#"<?php
function h($n, $m) { echo "handler:$n:$m\n"; return false; }
set_error_handler("h");
if ($argc > 9) { require "never.php"; }
echo "a\n";
try { require "nope.php"; } catch (Error $e) { echo get_class($e), ":", $e->getMessage(), ":", $e->getLine(), "\n"; }
try { $v = require_once "nope2.php"; } catch (Error $e) { echo $e->getMessage(), "\n"; }
$x = false && require "nope3.php";
echo "ok\n";
require "nope4.php";
echo "unreached";
"#,
    );
    assert!(!out.success, "{}", out.stdout);
    for part in [
        "a\nhandler:2:require(nope.php): Failed to open stream: No such file or directory\n",
        "Error:Failed opening required 'nope.php' (include_path=",
        "Failed opening required 'nope2.php'",
        "ok\n",
        "Fatal error: Uncaught Error: Failed opening required 'nope4.php'",
    ] {
        assert!(out.stdout.contains(part), "missing {part:?} in {}", out.stdout);
    }
    assert!(!out.stdout.contains("nope3") && !out.stdout.contains("never.php") && !out.stdout.contains("unreached"), "{}", out.stdout);
}

/// A literal fragment that declares a function or a builtin class a second time compiles, and the
/// eval ends the program with php's fatal (`php -n`) after what came before it has printed.
#[test]
fn test_literal_eval_redeclaration_is_fatal_when_it_runs() {
    for (source, message) in [
        (
            "<?php\nfunction twice(): int { return 1; }\necho \"a\\n\";\neval('function twice(): int { return 2; }');\necho \"no\";\n",
            "Fatal error: Cannot redeclare function twice() (previously declared in ",
        ),
        (
            "<?php\nclass Twin {}\necho \"a\\n\";\neval('class Twin {}');\necho \"no\";\n",
            "Fatal error: Cannot redeclare class Twin (previously declared in ",
        ),
        (
            "<?php\n\necho \"a\\n\";\neval('class SplStack {}');\necho \"no\";\n",
            "Fatal error: Cannot redeclare class SplStack",
        ),
    ] {
        let out = compile_and_run_capture_raw(source);
        assert!(!out.success, "{}", out.stdout);
        assert!(out.stdout.starts_with("a\n") && out.stdout.contains(message), "{} {}", out.stdout, out.stderr);
        assert!(!out.stdout.ends_with("no"), "{}", out.stdout);
    }
}

/// A literal `eval()` that fails when it runs throws at the eval, with php's class and message
/// (`php -n`: `ParseError: syntax error, unexpected token ";"`), after the code before it has printed; the rest of the program compiles.
#[test]
fn test_literal_eval_parse_error_throws_at_the_eval_site() {
    let out = compile_and_run(
        r#"<?php
echo "before\n";
try {
    eval('echo ;');
    echo "not reached\n";
} catch (Throwable $e) {
    echo get_class($e), ": ", $e->getMessage(), "\n";
}
echo "after\n";
"#,
    );
    assert_eq!(out, "before\nParseError: syntax error, unexpected token \";\"\nafter\n");
}

/// A throwable raised by a literal fragment names the fragment as its file and counts its line
/// inside the fragment, and so does the ParseError of a fragment that does not parse (`php -n`).
#[test]
fn test_literal_eval_throwables_name_the_fragment_and_its_line() {
    let out = compile_and_run(
        r#"<?php
function where(Throwable $e): string {
    return basename($e->getFile()) . ":" . $e->getLine() . "|" . $e->getMessage();
}
try {
    eval("\n\nthrow new RuntimeException('boom');");
} catch (RuntimeException $e) {
    echo where($e), "\n";
}
try {
    eval("\$a = 1;\nfoo bar;\n");
} catch (ParseError $e) {
    echo where($e), "\n";
}
try {
    eval(123);
} catch (ParseError $e) {
    echo where($e), "\n";
}
"#,
    );
    assert_eq!(
        out,
        "test.php(6) : eval()'d code:3|boom\n\
         test.php(11) : eval()'d code:2|syntax error, unexpected identifier \"bar\"\n\
         test.php(16) : eval()'d code:1|syntax error, unexpected end of file\n"
    );
}

/// An uncaught `ParseError` or `CompileError` is reported as the compile diagnostic it stands for,
/// without "Uncaught" or a trace, while a subclass keeps the ordinary report (`php -n`).
#[test]
fn test_uncaught_parse_and_compile_errors_are_reported_as_php_does() {
    for (class, prefix) in [("ParseError", "Parse error"), ("CompileError", "Fatal error")] {
        let out = compile_and_run_capture_raw(&format!(
            "<?php\necho \"a\\n\";\nthrow new {class}(\"boom\");\n"
        ));
        assert!(!out.success);
        assert!(
            out.stdout.starts_with(&format!("a\n\n{prefix}: boom in ")) && out.stdout.ends_with("test.php on line 3\n"),
            "{}",
            out.stdout
        );
        assert!(!out.stdout.contains("Uncaught"), "{}", out.stdout);
    }
}

/// A literal `eval()` that fails when it runs throws at the eval, with php's class and message
/// (`php -n`: `Error: Call to undefined function nope()`), after the code before it has printed; the rest of the program compiles.
#[test]
fn test_literal_eval_undefined_function_throws_at_the_eval_site() {
    let out = compile_and_run(
        r#"<?php
echo "before\n";
try {
    eval('nope(1);');
    echo "not reached\n";
} catch (Throwable $e) {
    echo get_class($e), ": ", $e->getMessage(), "\n";
}
echo "after\n";
"#,
    );
    assert_eq!(out, "before\nError: Call to undefined function nope()\nafter\n");
}

/// A literal `eval()` that fails when it runs throws at the eval, with php's class and message
/// (`php -n`: `TypeError: strlen(): Argument #1 ($string) must be of type string, array given`), after the code before it has printed; the rest of the program compiles.
#[test]
fn test_literal_eval_wrong_argument_type_throws_at_the_eval_site() {
    let out = compile_and_run(
        r#"<?php
echo "before\n";
try {
    eval('echo strlen([1]);');
    echo "not reached\n";
} catch (Throwable $e) {
    echo get_class($e), ": ", $e->getMessage(), "\n";
}
echo "after\n";
"#,
    );
    assert_eq!(out, "before\nTypeError: strlen(): Argument #1 ($string) must be of type string, array given\nafter\n");
}

/// A literal `eval()` that fails when it runs throws at the eval, with php's class and message
/// (`php -n`: `ArgumentCountError: strlen() expects exactly 1 argument, 0 given`), after the code before it has printed; the rest of the program compiles.
#[test]
fn test_literal_eval_wrong_argument_count_throws_at_the_eval_site() {
    let out = compile_and_run(
        r#"<?php
echo "before\n";
try {
    eval('echo strlen();');
    echo "not reached\n";
} catch (Throwable $e) {
    echo get_class($e), ": ", $e->getMessage(), "\n";
}
echo "after\n";
"#,
    );
    assert_eq!(out, "before\nArgumentCountError: strlen() expects exactly 1 argument, 0 given\nafter\n");
}

/// A literal `eval()` that fails when it runs throws at the eval, with php's class and message
/// (`php -n`: `Error: Class "Nope" not found`), after the code before it has printed; the rest of the program compiles.
#[test]
fn test_literal_eval_undefined_class_throws_at_the_eval_site() {
    let out = compile_and_run(
        r#"<?php
echo "before\n";
try {
    eval('$x = new Nope();');
    echo "not reached\n";
} catch (Throwable $e) {
    echo get_class($e), ": ", $e->getMessage(), "\n";
}
echo "after\n";
"#,
    );
    assert_eq!(out, "before\nError: Class \"Nope\" not found\nafter\n");
}

/// Shapes that bind or mention a variable besides its one literal assignment and `eval($code)`:
/// each disqualifies the inline `eval($code)`, which then needs the interpreter.
#[test]
fn test_eval_of_a_local_with_another_binding_or_use_is_not_inlined() {
    let shapes: &[(&str, &str)] = &[
        ("parameter", "function f($code) {} "),
        ("global statement", "function g() { global $code; } "),
        ("static variable", "function h() { static $code = 1; } "),
        ("foreach value", "foreach ([1] as $code) {} "),
        ("foreach key", "foreach ([1] as $code => $v) {} "),
        ("closure use", "$f = function () use ($code) {}; "),
        ("closure parameter", "$f = function ($code) {}; "),
        ("list destructuring", "[$code] = ['echo 2;']; "),
        ("by-reference argument", "preg_match('/x/', 'x', $code); "),
        ("catch variable", "try { } catch (Exception $code) { } "),
        ("increment", "$code++; "),
        ("variable variable", "$n = 'c' . 'ode'; $$n = 'echo 2;'; "),
        ("compact", "$all = compact('code'); "),
        ("extract", "extract(['code' => 'echo 2;']); "),
        ("array key", "$all = ['code' => 1]; "),
        ("second assignment", "$code = 'echo 3;'; "),
    ];
    for (shape, extra) in shapes {
        let source = format!("<?php\n$code = 'echo 1;';\n{extra}\neval($code);\n");
        let refused = std::panic::catch_unwind(|| compile_and_run(&source));
        let payload = refused.expect_err(&format!("{shape}: must not compile without the interpreter"));
        let err = payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
            .unwrap_or_default();
        assert!(err.contains("interpreter"), "{shape}: {err}");
    }
}

/// A diagnostic raised inside an eval fragment that is NOT a php run-time error (an elephc refusal)
/// stays a build error: turning it into a throw would change a program php may run fine.
#[test]
fn test_unmapped_fragment_diagnostic_still_fails_the_build() {
    let refused = std::panic::catch_unwind(|| {
        compile_and_run("<?php\necho \"before\\n\";\neval('echo buffer_len(1);');\n")
    });
    let payload = refused.expect_err("an elephc-only refusal inside a fragment must not compile");
    let err = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
        .unwrap_or_default();
    assert!(err.contains("buffer_len"), "{err}");
}

/// Emits the optimized EIR module text of `source`.
fn emitted_ir(source: &str) -> String {
    let dir = make_cli_test_dir("elephc_callable_param_merge_ir");
    let path = dir.join("main.php");
    std::fs::write(&path, source).unwrap();
    let output = elephc_cli_command(&dir).arg("--emit-ir").arg(&path).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    std::fs::remove_dir_all(dir).unwrap();
    String::from_utf8(output.stdout).unwrap()
}

/// Returns the printed EIR line of the first descriptor invocation inside `function show`.
fn show_invoke_line(ir: &str) -> String {
    ir.split("function show(")
        .nth(1)
        .unwrap_or_else(|| panic!("missing function show in:\n{ir}"))
        .split("\n  function ")
        .next()
        .unwrap()
        .lines()
        .find(|line| line.contains("= callable_descriptor_invoke "))
        .unwrap_or_else(|| panic!("no descriptor invocation in show:\n{ir}"))
        .trim()
        .to_string()
}

/// Callers that agree keep the typed invocation: the result is an unboxed int.
#[test]
fn test_agreeing_callbacks_keep_the_typed_invocation_result() {
    let ir = emitted_ir(
        r#"<?php
function show(callable $f): void { $r = $f(); echo $r + 1, "\n"; }
show(fn() => 7);
show(fn() => 9);
"#,
    );
    let line = show_invoke_line(&ir);
    assert!(line.contains(": I64 php=int = callable_descriptor_invoke "), "{line}");
}

/// Callbacks that differ only in parameter name and default expression keep the typed path.
#[test]
fn test_callbacks_differing_only_in_parameter_names_keep_the_typed_invocation() {
    let ir = emitted_ir(
        r#"<?php
function show(callable $f): void { $r = $f(3); echo $r + 1, "\n"; }
show(fn(int $x, int $z = 1): int => $x + $z);
show(fn(int $y, int $w = 5): int => $y + 2 + $w);
"#,
    );
    let line = show_invoke_line(&ir);
    assert!(line.contains(": I64 php=int = callable_descriptor_invoke "), "{line}");
}

/// Reflection that only inspects does not turn the typed path off for the whole program.
#[test]
fn test_reflection_inspection_keeps_the_typed_invocation() {
    let ir = emitted_ir(
        r#"<?php
function show(callable $f): void { $r = $f(); echo $r + 1, "\n"; }
show(fn() => 7);
$rf = new ReflectionFunction('strlen');
echo $rf->getNumberOfParameters(), "\n";
"#,
    );
    let line = show_invoke_line(&ir);
    assert!(line.contains(": I64 php=int = callable_descriptor_invoke "), "{line}");
}

/// A function reflected by name and invoked has an unseen caller (ReflectionFunction takes a
/// literal name only, so the name is what exposes it).
#[test]
fn test_reflection_invocation_makes_callbacks_opaque() {
    let ir = emitted_ir(
        r#"<?php
function show(callable $f): void { $r = $f(); echo $r + 1, "\n"; }
show(fn() => 7);
$rf = new ReflectionFunction('show');
$rf->invoke(fn() => 2.5);
"#,
    );
    let line = show_invoke_line(&ir);
    assert!(line.contains(": Heap(Mixed) php=mixed own=owned = callable_descriptor_invoke "), "{line}");
}

/// Disagreeing callers degrade the invocation to the boxed dynamic result.
#[test]
fn test_disagreeing_callbacks_take_the_dynamic_invocation_result() {
    let ir = emitted_ir(
        r#"<?php
function show(callable $f): void { $r = $f(); echo $r + 1, "\n"; }
show(fn() => 7);
show(fn() => 9.5);
"#,
    );
    let line = show_invoke_line(&ir);
    assert!(line.contains(": Heap(Mixed) php=mixed own=owned = callable_descriptor_invoke "), "{line}");
}

/// A function named by a string literal can be reached by a caller the call scan cannot see,
/// so even a single visible callback does not type its invocation.
#[test]
fn test_function_reachable_by_name_does_not_trust_its_one_visible_caller() {
    let ir = emitted_ir(
        r#"<?php
function show(callable $f): void { $r = $f(); echo $r + 1, "\n"; }
show(fn() => 7);
call_user_func('show', fn() => 9.5);
"#,
    );
    let line = show_invoke_line(&ir);
    assert!(line.contains(": Heap(Mixed) php=mixed own=owned = callable_descriptor_invoke "), "{line}");
}
