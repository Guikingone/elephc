//! Purpose:
//! Regressions for the file a codegen-raised `Error` reports, and for the `$code` property a
//! natively built Throwable shows when the program widens `$code` to `mixed`.
//!
//! Called from:
//! - The Core class codegen integration module.
//!
//! Key details:
//! - Expected output is `php -n`'s: an `Error` raised by code in an included file names THAT file
//!   in `getFile()`, not the entry script (Symfony's console prints it as `In Process.php line N`).
//! - The `$code` fixture stores a string in `$code` (as PDOException does), which switches the
//!   compact Throwable layout to a boxed slot; php still shows `int(0)` for an exception built
//!   without a code.

use crate::support::*;

/// A runtime-raised `Error` (undefined method, missing class by name) in an included file reports
/// that file and its own line, caught or not.
#[test]
fn test_core_error_raised_in_an_included_file_names_that_file() {
    let main = "<?php\nrequire __DIR__ . '/lib.php';\nforeach (['undef', 'cls'] as $kind) {\n    try {\n        if ($kind === 'undef') { undef_method(); } else { missing_class('Missing\\\\Klass'); }\n    } catch (Error $e) {\n        echo get_class($e), ': ', $e->getMessage(), ' @', basename($e->getFile()), ':', $e->getLine(), \"\\n\";\n    }\n}\n";
    let lib = "<?php\nfunction undef_method() { $o = new stdClass; return $o->nope(); }\nfunction missing_class($cls) { return new $cls(); }\n";
    let out = compile_cli_files_and_run(&[("main.php", main), ("lib.php", lib)], "main.php");
    assert_eq!(
        out,
        "Error: Call to undefined method stdClass::nope() @lib.php:2\nError: Class \"Missing\\Klass\" not found @lib.php:3\n"
    );
}

/// An exception built without a code reads `0` through a property read, an array cast and a
/// dump when the program widens `$code` to `mixed`, whether it was built by `new` or raised by
/// the runtime.
#[test]
fn test_core_throwable_without_a_code_shows_int_zero_when_code_is_mixed() {
    let out = compile_and_run(
        r#"<?php
class Coded extends Exception {
    public function __construct(string $m) { parent::__construct($m); $this->code = "42S02"; }
}
class Plain extends RuntimeException { public function read() { return $this->code; } }
function make(): Plain { return new Plain("no code"); }
$p = make();
var_dump($p->read());
$a = (array)$p;
var_dump($a["\0*\0code"]);
try { $o = new stdClass; $o->nope(); } catch (Error $e) {
    var_dump((array)$e === [] ? null : ((array)$e)["\0*\0code"]);
}
var_dump((new Coded("x"))->getCode());
"#,
    );
    assert_eq!(out, "int(0)\nint(0)\nint(0)\nstring(5) \"42S02\"\n");
}

/// `new ReflectionClass` / `ReflectionEnum` on a missing class raise php's code `-1`; the member
/// failures keep `0`. Symfony's console logs `exited with code "-1"` for it. Output is `php -n`'s.
#[test]
fn test_core_reflection_missing_class_exception_code_is_minus_one() {
    let out = compile_and_run(
        r#"<?php
function t(callable $f) { try { $f(); } catch (Throwable $e) { echo get_class($e), ' ', var_export($e->getCode(), true), ' ', $e->getMessage(), "\n"; } }
$n = $argc > 5 ? 'x' : 'App\\Nosuch';
t(fn() => new ReflectionClass($n));
t(fn() => new ReflectionClass('Lit\\Nosuch'));
t(fn() => new ReflectionEnum($n));
t(fn() => new ReflectionMethod($n, 'x'));
t(fn() => (new ReflectionClass('stdClass'))->getMethod('nope'));
"#,
    );
    assert_eq!(
        out,
        "ReflectionException -1 Class \"App\\Nosuch\" does not exist\nReflectionException -1 Class \"Lit\\Nosuch\" does not exist\nReflectionException -1 Class \"App\\Nosuch\" does not exist\nReflectionException 0 Class \"App\\Nosuch\" does not exist\nReflectionException 0 Method stdClass::nope() does not exist\n"
    );
}

/// Throwables raised by runtime helpers and builtin guards (`ValueError`, `DivisionByZeroError`)
/// also show `int(0)` in the `$code` property when the program widens `$code` to `mixed`.
/// Expected output is `php -n`'s.
#[test]
fn test_core_runtime_helper_throwables_show_int_zero_code_when_code_is_mixed() {
    let out = compile_and_run(
        r#"<?php
class Coded extends Exception {
    public function __construct(string $m) { parent::__construct($m); $this->code = "42S02"; }
}
function t(callable $f) { try { $f(); } catch (Throwable $e) { echo get_class($e), ' '; var_dump(((array)$e)["\0*\0code"]); var_dump($e->getCode()); } }
$n = $argc + 2;
t(fn() => array_combine([1], range(1, $n)));
t(fn() => array_fill(0, -$n, 1));
t(fn() => str_repeat('x', -$n));
t(fn() => intdiv(1, $argc - 1));
var_dump((new Coded("x"))->getCode());
"#,
    );
    let one = "int(0)\nint(0)\n";
    assert_eq!(
        out,
        format!("ValueError {one}ValueError {one}ValueError {one}DivisionByZeroError {one}string(5) \"42S02\"\n")
    );
}
