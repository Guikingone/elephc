//! Purpose:
//! Locations of uncaught and caught engine errors: a binding `TypeError` raised in the callee's
//! frame, and `Call to a member function m() on null`.
//!
//! Oracle: every expected text below is `php -n` output with the script path replaced by `F`.

use crate::support::*;

/// Replaces every absolute path ending in `test.php` with `F`, so an output can be compared with
/// php's byte for byte apart from where the script lives.
fn strip_script_paths(output: &str) -> String {
    let mut out = String::new();
    let mut rest = output;
    while let Some(end) = rest.find("test.php") {
        let head = &rest[..end];
        let start = head
            .rfind(|c: char| c.is_whitespace() || c == '\'')
            .map_or(0, |index| index + 1);
        out.push_str(&head[..start]);
        out.push('F');
        rest = &rest[end + "test.php".len()..];
    }
    out.push_str(rest);
    out
}

/// Regression for elephc-nsbi: an uncaught `TypeError` from a user function's parameter type is
/// raised inside the callee, so php names the call site in the message, closes it with `and defined
/// in F:<declaration line>`, lists the callee as frame `#0 F(<call line>): f('x')` and reports
/// `thrown in F on line <declaration line>`.
#[test]
fn test_uncaught_user_function_argument_type_error_is_raised_in_the_callee() {
    let err = compile_and_run_expect_failure("<?php\nfunction f(int $i) {}\nf(\"x\");\n");
    let err = strip_script_paths(&err);
    assert!(
        err.contains(
            "Fatal error: Uncaught TypeError: f(): Argument #1 ($i) must be of type int, string given, called in F on line 3 and defined in F:2\nStack trace:\n#0 F(3): f('x')\n#1 {main}\n  thrown in F on line 2"
        ),
        "unexpected report: {err:?}"
    );
}

/// The caught side of the same defect: `getLine()` is the declaration line, `getTrace()` holds the
/// callee frame, `getMessage()` keeps php's `called in` clause without `and defined`, and
/// `(string)$e` adds `and defined in`.
#[test]
fn test_caught_user_function_argument_type_error_is_located_in_the_callee() {
    let out = compile_and_run(
        "<?php\nfunction f(int $i){\n  return 1;\n}\ntry { f(\"x\"); } catch (TypeError $t) {\n echo $t->getLine(),\"\\n\"; echo count($t->getTrace()),\"\\n\"; echo $t->getTraceAsString(),\"\\n\"; echo $t->getMessage(),\"\\n\"; echo (string)$t, \"\\n\"; }\n",
    );
    let out = strip_script_paths(&out);
    assert_eq!(
        out,
        "2\n1\n#0 F(5): f('x')\n#1 {main}\nf(): Argument #1 ($i) must be of type int, string given, called in F on line 5\nTypeError: f(): Argument #1 ($i) must be of type int, string given, called in F on line 5 and defined in F:2\nStack trace:\n#0 F(5): f('x')\n#1 {main}\n"
    );
}

/// The run-time int-coercion path: a string only the call knows is refused inside the callee too.
/// A numeric string still binds.
#[test]
fn test_uncaught_runtime_string_at_int_parameter_is_raised_in_the_callee() {
    let err = compile_and_run_expect_failure(
        "<?php\nfunction f(int $i){\n  return 1;\n}\n$v = \"a\" . $argc;\nf($v);\n",
    );
    let err = strip_script_paths(&err);
    assert!(
        err.contains(
            "Fatal error: Uncaught TypeError: f(): Argument #1 ($i) must be of type int, string given, called in F on line 6 and defined in F:2\nStack trace:\n#0 F(6): f('a1')\n#1 {main}\n  thrown in F on line 2"
        ),
        "unexpected report: {err:?}"
    );
    let out = compile_and_run(
        "<?php\nfunction f(int $i){\n  return $i + 1;\n}\n$v = \"4\" . ($argc - 1);\necho f($v);\n",
    );
    assert_eq!(out, "41");
}

/// Regression for elephc-u5gi: an uncaught `Call to a member function foo() on null` carried no
/// location, so the report lacked ` in F:3` and the `thrown in` line.
#[test]
fn test_uncaught_method_call_on_null_reports_its_location() {
    let err = compile_and_run_expect_failure("<?php\n$o = null;\n$o->foo();\n");
    let err = strip_script_paths(&err);
    assert!(
        err.contains(
            "Fatal error: Uncaught Error: Call to a member function foo() on null in F:3\nStack trace:\n#0 {main}\n  thrown in F on line 3"
        ),
        "unexpected report: {err:?}"
    );
}

/// The caught form answers the call's own line.
#[test]
fn test_caught_method_call_on_null_has_the_call_line() {
    let out = compile_and_run(
        "<?php\n$o = null;\ntry {\n  $o->foo();\n} catch (Error $e) { echo $e->getLine(), \"|\", $e->getMessage(); }\n",
    );
    assert_eq!(out, "4|Call to a member function foo() on null");
}

/// php runs every live destructor after an uncaught exception's report, a variable's object and
/// a cycle member alike (`php -n`: report, `dtor a`, `dtor b`).
#[test]
fn test_uncaught_exception_still_runs_the_destructors() {
    let err = compile_and_run_expect_failure(
        "<?php\nclass D { public $peer; function __construct(public $n) {} function __destruct() { echo \"dtor {$this->n}\\n\"; } }\n$a = new D('a'); $b = new D('b'); $b->peer = $b;\nthrow new Exception('boom');\n",
    );
    let err = strip_script_paths(&err);
    assert!(
        err.ends_with("thrown in F on line 4\ndtor a\ndtor b\n"),
        "destructors must follow the report: {err:?}"
    );
}

/// An exception leaving a generator names the frames it was created under, though the generator's
/// stack is gone when the report is written, and the abandoned locals are destroyed before it.
#[test]
fn test_uncaught_exception_from_a_generator_keeps_its_frames() {
    let out = compile_and_run_expect_failure(
        r#"<?php
class D { function __construct(public string $n) {} function __destruct() { echo "~{$this->n}\n"; } }
function g() { $d = new D('gen'); yield 1; throw new Exception('in gen'); }
function a() { $l = new D('a'); foreach (g() as $v) { echo $v, "\n"; } }
a();
"#,
    );
    let out = strip_script_paths(&out);
    assert!(
        out.contains(
            "1\n~gen\n~a\n\nFatal error: Uncaught Exception: in gen in F:3\nStack trace:\n#0 F(4): g()\n#1 F(5): a()\n#2 {main}\n  thrown in F on line 3"
        ),
        "unexpected report: {out:?}"
    );
}

/// A destructor that throws while the abandoned locals are destroyed joins the reported chain.
#[test]
fn test_uncaught_exception_chains_the_one_a_destructor_throws() {
    let out = compile_and_run_expect_failure(
        r#"<?php
class D { function __destruct() { throw new LogicException('in destructor'); } }
function b() {
    $d = new D;
    throw new Exception('x');
}
b();
"#,
    );
    let out = strip_script_paths(&out);
    assert!(
        out.contains(
            "Fatal error: Uncaught Exception: x in F:5\nStack trace:\n#0 F(7): b()\n#1 {main}\n\nNext LogicException: in destructor in F:2\nStack trace:\n#0 F(7): D->__destruct()\n#1 {main}\n  thrown in F on line 2"
        ),
        "unexpected report: {out:?}"
    );
}

/// `exit()` in a generator iterated by a fiber destroys the generator's locals, the fiber's, then
/// those of the frame that started the fiber, before the shutdown functions run.
#[test]
fn test_exit_in_nested_coroutines_unwinds_every_resumer() {
    let out = compile_and_run(
        r#"<?php
class D { function __construct(public string $n) {} function __destruct() { echo "~{$this->n}\n"; } }
$f = new Fiber(function () { $d = new D('body'); $g = (function () { $e = new D('inner'); yield 1; exit("bye\n"); })(); foreach ($g as $v) { echo $v, "\n"; } });
function a($f) { $l = new D('resumer'); $f->start(); }
register_shutdown_function(function () { echo "shutdown\n"; });
a($f);
"#,
    );
    assert_eq!(out, "1\nbye\n~inner\n~body\n~resumer\nshutdown\n");
}

/// A `FiberError` is a whole Throwable: its line and previous link were read past its allocation.
#[test]
fn test_fiber_error_has_a_line_and_no_previous() {
    let out = compile_and_run(
        r#"<?php
$f = new Fiber(function () { Fiber::suspend(1); });
$f->start();
try {
    $f->start();
} catch (FiberError $e) { echo $e->getMessage(), '|', $e->getLine(), '|', $e->getPrevious() === null ? 'none' : 'some', "\n"; }
try { $f->getReturn(); } catch (FiberError $e) { echo $e->getMessage(), '|', $e->getLine(), "\n"; }
"#,
    );
    assert_eq!(
        out,
        "Cannot start a fiber that has already been started|5|none\nCannot get fiber return value: The fiber has not returned|7\n"
    );
}
