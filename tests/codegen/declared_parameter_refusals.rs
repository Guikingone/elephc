//! Purpose:
//! What a declared parameter refuses when the call runs: php's `TypeError` text, the conversions
//! it accepts instead, and the internal classes and functions that check their own arguments.
//!
//! Called from:
//! - `cargo test` through the codegen integration-test harness.
//!
//! Key details:
//! - These programs are valid php, so they compile; only `--strict-locals` refuses some of them
//!   earlier (`tests/error_tests/`).
//! - Oracle: every expected text below is `php -n` output with the script path replaced by `F`.

use crate::support::*;

/// Replaces every absolute path ending in `test.php` with `F`, so an output can be compared with
/// php's byte for byte apart from where the script lives.
pub(crate) fn strip_script_paths(output: &str) -> String {
    let mut out = String::new();
    let mut rest = output;
    while let Some(end) = rest.find("test.php") {
        let head = &rest[..end];
        let start = head
            .rfind(|c: char| c.is_whitespace() || c == '\'' || c == ':' || c == '{')
            .map_or(0, |index| index + 1);
        out.push_str(&head[..start]);
        out.push('F');
        rest = &rest[end + "test.php".len()..];
    }
    out.push_str(rest);
    out
}

/// A `Closure` parameter refuses a callable array or string, literal or held in a local, for a
/// function, a method, a static method, a constructor and a closure; a real closure still binds.
#[test]
fn test_closure_parameter_refuses_other_callables() {
    let source = r##"<?php
class B { public static function left(): int { return 1; } public static function right(): int { return 2; } public function m(): int { return 5; } }
function consume(Closure $callback): int { return $callback(); }
function n(?Closure $callback): int { return $callback ? $callback() : 0; }
class T { public function __construct(public ?Closure $p = null) {} public function f(Closure $c): int { return $c(); } public static function s(Closure $c): int { return $c(); } }
function choose(int $value): int { if ($value > 0) { $callback = [B::class, 'left']; } else { $callback = [B::class, 'right']; } return consume($callback); }
function t(callable $f) { try { echo $f(), "\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
t(fn() => choose($argc));
t(fn() => consume([B::class, 'left']));
t(fn() => consume([new B, 'm']));
t(fn() => consume('strlen'));
t(function () { $c = [new B, 'm']; return consume($c); });
t(function () { $c = [B::class, 'left']; return n($c); });
t(function () { $c = [B::class, 'left']; return (new T)->f($c); });
t(function () { $c = [B::class, 'left']; return T::s($c); });
t(function () { $c = [B::class, 'left']; new T($c); return 1; });
t(function () { $c = [B::class, 'left']; return (function (Closure $z) { return $z(); })($c); });
t(fn() => consume(B::left(...)));
t(fn() => consume(fn() => 7));
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"consume(): Argument #1 ($callback) must be of type Closure, array given, called in F on line 6
consume(): Argument #1 ($callback) must be of type Closure, array given, called in F on line 9
consume(): Argument #1 ($callback) must be of type Closure, array given, called in F on line 10
consume(): Argument #1 ($callback) must be of type Closure, string given, called in F on line 11
consume(): Argument #1 ($callback) must be of type Closure, array given, called in F on line 12
n(): Argument #1 ($callback) must be of type ?Closure, array given, called in F on line 13
T::f(): Argument #1 ($c) must be of type Closure, array given, called in F on line 14
T::s(): Argument #1 ($c) must be of type Closure, array given, called in F on line 15
T::__construct(): Argument #1 ($p) must be of type ?Closure, array given, called in F on line 16
{closure:{closure:F:17}:17}(): Argument #1 ($z) must be of type Closure, array given, called in F on line 17
1
7
"##
    );
}

/// A promoted or stored `Closure` parameter is refused when it is bound, not when the property is
/// written.
#[test]
fn test_promoted_and_stored_closure_parameters_name_the_call() {
    let source = r##"<?php
class T { public function __construct(public ?Closure $p = null) {} }
class U { public function __construct(public Closure $p) {} }
class V { public function __construct(?Closure $p = null) {} }
$c = ['B', 'left'];
foreach ([
    fn() => new T($c),
    fn() => new T([1]),
    fn() => new T(5),
    fn() => new U($c),
    fn() => new V($c),
    fn() => new T(p: $c)] as $f) try { $f(); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"T::__construct(): Argument #1 ($p) must be of type ?Closure, array given, called in F on line 7
T::__construct(): Argument #1 ($p) must be of type ?Closure, array given, called in F on line 8
T::__construct(): Argument #1 ($p) must be of type ?Closure, int given, called in F on line 9
U::__construct(): Argument #1 ($p) must be of type Closure, array given, called in F on line 10
V::__construct(): Argument #1 ($p) must be of type ?Closure, array given, called in F on line 11
T::__construct(): Argument #1 ($p) must be of type ?Closure, array given, called in F on line 12
"##
    );
}

/// A `Closure` parameter whose body keeps it as a value (stored in a property or an array) lives in
/// a boxed slot, and the boxed slot does not loosen what it accepts.
#[test]
fn test_closure_parameter_read_as_a_value_is_still_checked() {
    let source = r##"<?php
class T { private $q; public function __construct(Closure $p) { $this->q = $p; } function m(?Closure $z) { $this->q = $z; } }
function k(Closure $p) { $a = [$p]; return $a; }
foreach ([
    fn() => new T([1]),
    fn() => (new T(fn() => 1))->m("x"),
    fn() => k([1]),
    fn() => k("strlen"),
    fn() => k(fn() => 1)[0]()] as $f) try { $r = $f(); echo gettype($r), "\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"T::__construct(): Argument #1 ($p) must be of type Closure, array given, called in F on line 5
T::m(): Argument #1 ($z) must be of type ?Closure, string given, called in F on line 6
k(): Argument #1 ($p) must be of type Closure, array given, called in F on line 7
k(): Argument #1 ($p) must be of type Closure, string given, called in F on line 8
integer
"##
    );
}

/// A value piped into a typed closure is converted or refused like any argument, also when the
/// closure literal is inlined by the optimizer.
#[test]
fn test_piped_value_is_bound_to_the_closure_parameter() {
    let source = r##"<?php
function g() { return "nope" |> (function(int $n): int { return $n; }); }
function h() { return "12" |> (function(int $n): int { return $n + 1; }); }
function i($x) { return $x |> (function(int $n): int { return $n + 1; }); }
function j() { return [1] |> (fn(string $n): string => $n); }
function k() { return 1.5 |> (fn(int $n): int => $n); }
function l() { $f = function(int $n): int { return $n; }; return "nope" |> $f; }
foreach (['g','h','j','k','l'] as $f) { try { var_dump($f()); } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
foreach (["a", "3", 4, null] as $v) { try { var_dump(i($v)); } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
try { $r = "nope" |> (function(int $n): int { $copy = $n; return $copy; }); var_dump($r); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"{closure:g():2}(): Argument #1 ($n) must be of type int, string given, called in F on line 2
int(13)
{closure:j():5}(): Argument #1 ($n) must be of type string, array given, called in F on line 5

Deprecated: Implicit conversion from float 1.5 to int loses precision in F on line 6
int(1)
{closure:l():7}(): Argument #1 ($n) must be of type int, string given, called in F on line 7
{closure:i():4}(): Argument #1 ($n) must be of type int, string given, called in F on line 4
int(4)
int(5)
{closure:i():4}(): Argument #1 ($n) must be of type int, null given, called in F on line 4
{closure:F:10}(): Argument #1 ($n) must be of type int, string given, called in F on line 10
"##
    );
}

/// Every sort function binds `$flags` as its second argument: numeric strings convert, others throw.
#[test]
fn test_sort_flags_are_bound_as_the_second_argument() {
    let source = r##"<?php
$a = [3, 1, 2];
foreach ([
    fn() => sort($a, "x"),
    fn() => rsort($a, "x"),
    fn() => asort($a, "x"),
    fn() => arsort($a, "x"),
    fn() => ksort($a, "x"),
    fn() => krsort($a, "x")] as $f) { try { $f(); } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
function w(array $a, $f) { sort($a, $f); return implode(",", $a); }
echo w([10, 9, "1e1"], "2"), "\n";
try { echo w([3,1], "x"), "\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { echo w([3,1], []), "\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { sort($a, []); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { array_multisort($a, "x"); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { array_unique($a, "x"); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"sort(): Argument #2 ($flags) must be of type int, string given
rsort(): Argument #2 ($flags) must be of type int, string given
asort(): Argument #2 ($flags) must be of type int, string given
arsort(): Argument #2 ($flags) must be of type int, string given
ksort(): Argument #2 ($flags) must be of type int, string given
krsort(): Argument #2 ($flags) must be of type int, string given
10,1e1,9
sort(): Argument #2 ($flags) must be of type int, string given
sort(): Argument #2 ($flags) must be of type int, array given
sort(): Argument #2 ($flags) must be of type int, array given
array_multisort(): Argument #2 must be an array or a sort flag
array_unique(): Argument #2 ($flags) must be of type int, string given
"##
    );
}

/// `BcMath\Number` methods refuse arrays, null, booleans and objects.
#[test]
fn test_bcmath_number_operands_are_checked() {
    let source = r##"<?php
use BcMath\Number;
$n = new Number(1);
$x = $argc > 5 ? 1 : [1];
foreach ([
    fn() => $n->add([1]),
    fn() => $n->sub(new stdClass),
    fn() => $n->mul(null),
    fn() => $n->div($x),
    fn() => $n->mod(true),
    fn() => $n->pow("z"),
    fn() => $n->add(1.5),
    fn() => $n->compare([1]),
    fn() => $n->add(1, [1]),
    fn() => $n->add(1, "x"),
    fn() => $n->powmod([1], 2),
    fn() => $n->divmod([1]),
    fn() => new Number([1]),
    fn() => new Number(new stdClass),
    fn() => $n->add("2")] as $f) { try { $r = $f(); var_dump(is_array($r) ? 'arr' : (string) (is_int($r) ? $r : $r)); } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"TypeError: BcMath\Number::add(): Argument #1 ($num) must be of type int, string, or BcMath\Number, array given
TypeError: BcMath\Number::sub(): Argument #1 ($num) must be of type int, string, or BcMath\Number, stdClass given

Deprecated: BcMath\Number::mul(): Passing null to parameter #1 ($num) of type BcMath\Number|string|int is deprecated in F on line 8
string(1) "0"
TypeError: BcMath\Number::div(): Argument #1 ($num) must be of type int, string, or BcMath\Number, array given
string(1) "0"
ValueError: BcMath\Number::pow(): Argument #1 ($exponent) is not well-formed

Deprecated: Implicit conversion from float 1.5 to int loses precision in F on line 12
string(1) "2"
TypeError: BcMath\Number::compare(): Argument #1 ($num) must be of type int, string, or BcMath\Number, array given
TypeError: BcMath\Number::add(): Argument #2 ($scale) must be of type ?int, array given
TypeError: BcMath\Number::add(): Argument #2 ($scale) must be of type ?int, string given
TypeError: BcMath\Number::powmod(): Argument #1 ($exponent) must be of type int, string, or BcMath\Number, array given
TypeError: BcMath\Number::divmod(): Argument #1 ($num) must be of type int, string, or BcMath\Number, array given
TypeError: BcMath\Number::__construct(): Argument #1 ($num) must be of type string|int, array given
TypeError: BcMath\Number::__construct(): Argument #1 ($num) must be of type string|int, stdClass given
string(1) "3"
"##
    );
}

/// `BcMath\Number` methods convert Stringable objects and floats with php's deprecations.
#[test]
fn test_bcmath_number_operands_are_converted() {
    let source = r##"<?php
use BcMath\Number;
class S { function __toString() { return "4"; } }
$n = new Number(1);
foreach ([
    fn() => $n->add(new S),
    fn() => $n->add(1.0),
    fn() => $n->add(1e30),
    fn() => $n->powmod(2, null),
    fn() => $n->add(false),
    fn() => new Number(null),
    fn() => new Number(1.5),
    fn() => $n->powmod(2, [1]),
    fn() => $n->add(fopen('php://memory','r')),
    fn() => $n->add(NAN)] as $f) { try { $r = $f(); echo $r, "\n"; } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"5
2
ValueError: BcMath\Number::add(): Argument #1 ($num) is not well-formed

Deprecated: BcMath\Number::powmod(): Passing null to parameter #2 ($modulus) of type BcMath\Number|string|int is deprecated in F on line 9
DivisionByZeroError: Modulo by zero
1

Deprecated: BcMath\Number::__construct(): Passing null to parameter #1 ($num) of type string|int is deprecated in F on line 11
0

Deprecated: Implicit conversion from float 1.5 to int loses precision in F on line 12
1
TypeError: BcMath\Number::powmod(): Argument #2 ($modulus) must be of type int, string, or BcMath\Number, array given
TypeError: BcMath\Number::add(): Argument #1 ($num) must be of type int, string, or BcMath\Number, resource given

Warning: unexpected NAN value was coerced to string in F on line 15
ValueError: BcMath\Number::add(): Argument #1 ($num) is not well-formed
"##
    );
}

/// `CallbackFilterIterator` and its recursive form give php's reason for refusing a callback, for a
/// literal name nothing declares as well.
#[test]
fn test_filter_iterator_callbacks_are_checked() {
    let source = r##"<?php
$x = $argc > 5 ? 'strlen' : 123;
foreach ([
    fn() => new CallbackFilterIterator(new ArrayIterator([]), 123),
    fn() => new RecursiveCallbackFilterIterator(new RecursiveArrayIterator([]), 123),
    fn() => new CallbackFilterIterator(new ArrayIterator([]), 'nofn'),
    fn() => new CallbackFilterIterator(new ArrayIterator([]), $x),
    fn() => new CallbackFilterIterator(new ArrayIterator([]), [1,2]),
    fn() => new CallbackFilterIterator(new ArrayIterator([]), ['X','y'])] as $f) { try { $f(); echo "ok\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"CallbackFilterIterator::__construct(): Argument #2 ($callback) must be a valid callback, no array or string given
RecursiveCallbackFilterIterator::__construct(): Argument #2 ($callback) must be a valid callback, no array or string given
CallbackFilterIterator::__construct(): Argument #2 ($callback) must be a valid callback, function "nofn" not found or invalid function name
CallbackFilterIterator::__construct(): Argument #2 ($callback) must be a valid callback, no array or string given
CallbackFilterIterator::__construct(): Argument #2 ($callback) must be a valid callback, first array member is not a valid class name or object
CallbackFilterIterator::__construct(): Argument #2 ($callback) must be a valid callback, class "X" not found
"##
    );
}

/// Directory and file iterators throw for a path that does not exist, whatever its PHP type.
#[test]
fn test_spl_file_classes_refuse_what_they_cannot_open() {
    let source = r##"<?php
foreach ([
    fn() => new SplFileInfo(123),
    fn() => new SplFileObject(123),
    fn() => new DirectoryIterator(123),
    fn() => new RecursiveDirectoryIterator(123),
    fn() => new FilesystemIterator(123),
    fn() => new GlobIterator(123),
    fn() => new DirectoryIterator(''),
    fn() => new SplTempFileObject("bad"),
    fn() => new FilesystemIterator(".", "bad"),
    fn() => new DirectoryIterator("/nonexistent")] as $f) { try { $f(); echo "ok\n"; } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } }
function mk($v) { return new SplFileObject($v); }
try { mk([1]); } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"ok
RuntimeException: SplFileObject::__construct(123): Failed to open stream: No such file or directory
UnexpectedValueException: DirectoryIterator::__construct(123): Failed to open directory: No such file or directory
UnexpectedValueException: RecursiveDirectoryIterator::__construct(123): Failed to open directory: No such file or directory
UnexpectedValueException: FilesystemIterator::__construct(123): Failed to open directory: No such file or directory
ok
ValueError: DirectoryIterator::__construct(): Argument #1 ($directory) must not be empty
TypeError: SplTempFileObject::__construct(): Argument #1 ($maxMemory) must be of type int, string given
TypeError: FilesystemIterator::__construct(): Argument #2 ($flags) must be of type int, string given
UnexpectedValueException: DirectoryIterator::__construct(/nonexistent): Failed to open directory: No such file or directory
TypeError: SplFileObject::__construct(): Argument #1 ($filename) must be of type string, array given
"##
    );
}

/// A subclass reports the declaring constructor, and `openFile()` reports itself.
#[test]
fn test_spl_file_open_failures_name_the_called_method() {
    let source = r##"<?php
class SF extends SplFileObject {} class DI extends DirectoryIterator {}
foreach ([
    fn() => new SF("/nonex"),
    fn() => new DI("/nonex"),
    fn() => new SplFileObject("/tmp"),
    fn() => new SplFileObject(""),
    fn() => new SplFileObject("/nonex/a", "w"),
    fn() => new DirectoryIterator("/etc/hosts"),
    fn() => new FilesystemIterator(""),
    fn() => new RecursiveDirectoryIterator(""),
    fn() => (new SplFileInfo("/nonex"))->openFile(),
    fn() => new SplFileObject("/etc/hosts", "r")] as $f) { try { $o = $f(); echo "ok\n"; } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"RuntimeException: SplFileObject::__construct(/nonex): Failed to open stream: No such file or directory
UnexpectedValueException: DirectoryIterator::__construct(/nonex): Failed to open directory: No such file or directory
LogicException: Cannot use SplFileObject with directories
ValueError: Path must not be empty
RuntimeException: SplFileObject::__construct(/nonex/a): Failed to open stream: No such file or directory
UnexpectedValueException: DirectoryIterator::__construct(/etc/hosts): Failed to open directory: Not a directory
ValueError: FilesystemIterator::__construct(): Argument #1 ($directory) must not be empty
ValueError: RecursiveDirectoryIterator::__construct(): Argument #1 ($directory) must not be empty
RuntimeException: SplFileInfo::openFile(/nonex): Failed to open stream: No such file or directory
ok
"##
    );
}

/// `$previous` is checked positionally, by name and through a parent constructor; a wrong message
/// type is still deferred when a descendant declares another constructor.
#[test]
fn test_throwable_previous_must_be_a_throwable() {
    let source = r##"<?php
class E2 extends Exception {}
class E3 extends RuntimeException { public function __construct($p) { parent::__construct("m", 1, $p); } }
$x = $argc > 5 ? null : 123; $n = $argc > 5 ? new Exception : null;
foreach ([
    fn() => new Exception('x', 0, previous: 123),
    fn() => new Exception('x', 0, 123),
    fn() => new E2('x', 0, "s"),
    fn() => new E3(5),
    fn() => new Exception('x', 0, $x),
    fn() => new Exception('x', 0, new stdClass),
    fn() => new ErrorException('x', 0, 1, 'f', 1, 123),
    fn() => new Error('x', 0, 123),
    fn() => new Exception('x', 0, $n),
    fn() => new E3(new Exception("in")),
    fn() => new Exception([1]),
    fn() => new Exception("x", "y"),
    fn() => new Exception("x", "7")] as $f) { try { $e = $f(); echo get_class($e), " ", $e->getCode(), " ", $e->getPrevious() === null ? 'none' : get_class($e->getPrevious()), "\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"Exception::__construct(): Argument #3 ($previous) must be of type ?Throwable, int given
Exception::__construct(): Argument #3 ($previous) must be of type ?Throwable, int given
Exception::__construct(): Argument #3 ($previous) must be of type ?Throwable, string given
Exception::__construct(): Argument #3 ($previous) must be of type ?Throwable, int given
Exception::__construct(): Argument #3 ($previous) must be of type ?Throwable, int given
Exception::__construct(): Argument #3 ($previous) must be of type ?Throwable, stdClass given
ErrorException::__construct(): Argument #6 ($previous) must be of type ?Throwable, int given
Error::__construct(): Argument #3 ($previous) must be of type ?Throwable, int given
Exception 0 none
E3 1 Exception
Exception::__construct(): Argument #1 ($message) must be of type string, array given
Exception::__construct(): Argument #2 ($code) must be of type int, string given
Exception 7 none
"##
    );
}

/// A union of `string` and `iterable` refuses an object that is neither Stringable nor Traversable.
#[test]
fn test_string_or_iterable_refuses_other_objects() {
    let source = r##"<?php
class P {} class St { function __toString() { return "st"; } }
function f(string|iterable $v) { return is_string($v) ? "s:$v" : gettype($v); }
function g(iterable|int $v) { return gettype($v); }
function h(string|iterable|null $v) { return gettype($v); }
foreach ([
    fn() => f(new P),
    fn() => f(new St),
    fn() => f(new ArrayIterator([])),
    fn() => f([1]),
    fn() => f(5),
    fn() => g(new P),
    fn() => g("5"),
    fn() => h(new P),
    fn() => h(null),
    fn() => f(null),
    fn() => (fn(string|iterable $z) => 1)(new P)] as $c) { try { echo $c(), "\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"f(): Argument #1 ($v) must be of type Traversable|array|string, P given, called in F on line 7
s:st
object
array
s:5
g(): Argument #1 ($v) must be of type Traversable|array|int, P given, called in F on line 12
integer
h(): Argument #1 ($v) must be of type Traversable|array|string|null, P given, called in F on line 14
NULL
f(): Argument #1 ($v) must be of type Traversable|array|string, null given, called in F on line 16
{closure:{closure:F:17}:17}(): Argument #1 ($z) must be of type Traversable|array|string, P given, called in F on line 17
"##
    );
}

/// A closure local unset in a branch reads as undefined, and calling it says what php says.
#[test]
fn test_unset_in_both_branches_leaves_the_local_undefined() {
    let source = r##"<?php
function u($c) { $f = fn() => 1; if ($c) { unset($f); } else { echo $f(), "\n"; } return isset($f); }
var_dump(u(true), u(false));
function v($c) { $f = fn() => 1; if ($c) { unset($f); } else { unset($f); } return isset($f); }
var_dump(v(true));
function w($c) { $f = fn() => 1; if ($c) { unset($f); } else { $f = null; } try { return $f(); } catch (Error $e) { return $e->getMessage(); } }
var_dump(w(true), w(false));
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"1
bool(false)
bool(true)
bool(false)

Warning: Undefined variable $f in F on line 6
string(34) "Value of type null is not callable"
string(34) "Value of type null is not callable"
"##
    );
}

/// `callable`, `false` and union parameters end their `TypeError` with the call site.
#[test]
fn test_argument_errors_name_the_call_site() {
    let source = r##"<?php
class Foo {}
function a(callable $f) {} function b(false $f) {} function c(int|string $f) {} function d(Foo|int $f) {} function e(?callable $f) {} function i(int|false $x){} class K { static function s(callable $f) {} function m(int|string $x) {} function __construct(callable|null $x = null) {} }
foreach ([
    fn() => a(5),
    fn() => b(true),
    fn() => c([]),
    fn() => d([]),
    fn() => e(5),
    fn() => K::s("nope"),
    fn() => (new K)->m([]),
    fn() => new K(7),
    fn() => i([]),
    fn() => a("nope"),
    fn() => (function (int|string $q) {})([])] as $c) { try { $c(); echo "ok\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"a(): Argument #1 ($f) must be of type callable, int given, called in F on line 5
b(): Argument #1 ($f) must be of type false, true given, called in F on line 6
c(): Argument #1 ($f) must be of type string|int, array given, called in F on line 7
d(): Argument #1 ($f) must be of type Foo|int, array given, called in F on line 8
e(): Argument #1 ($f) must be of type ?callable, int given, called in F on line 9
K::s(): Argument #1 ($f) must be of type callable, string given, called in F on line 10
K::m(): Argument #1 ($x) must be of type string|int, array given, called in F on line 11
K::__construct(): Argument #1 ($x) must be of type ?callable, int given, called in F on line 12
i(): Argument #1 ($x) must be of type int|false, array given, called in F on line 13
a(): Argument #1 ($f) must be of type callable, string given, called in F on line 14
{closure:{closure:F:15}:15}(): Argument #1 ($q) must be of type string|int, array given, called in F on line 15
"##
    );
}

/// NAN converted to a `string` parameter through `call_user_func()` warns on the line that declares
/// the callee.
#[test]
fn test_call_user_func_warns_on_the_callee_declaration_line() {
    let source = r##"<?php
function f(): float { return NAN; }
function g(string $s): string { return $s; }
function run() {
echo call_user_func('g', f()), "\n";
}
run();
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"
Warning: unexpected NAN value was coerced to string in F on line 3
NAN
"##
    );
}

/// Stream functions throw a catchable `TypeError` for false, null, scalars, arrays and objects.
#[test]
fn test_stream_functions_throw_for_values_that_are_no_stream() {
    let source = r##"<?php
function r($v) { foreach ([
    fn() => fclose($v),
    fn() => fgets($v),
    fn() => fwrite($v, "x"),
    fn() => feof($v),
    fn() => fread($v, 3),
    fn() => stream_get_contents($v),
    fn() => fseek($v, 0),
    fn() => ftell($v),
    fn() => rewind($v),
    fn() => fflush($v)] as $f) { try { var_dump($f()); } catch (TypeError $e) { echo $e->getMessage(), "\n"; } } }
foreach ([false, null, 5, "s", [1], new stdClass] as $v) r($v);
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"fclose(): Argument #1 ($stream) must be of type resource, false given
fgets(): Argument #1 ($stream) must be of type resource, false given
fwrite(): Argument #1 ($stream) must be of type resource, false given
feof(): Argument #1 ($stream) must be of type resource, false given
fread(): Argument #1 ($stream) must be of type resource, false given
stream_get_contents(): Argument #1 ($stream) must be of type resource, false given
fseek(): Argument #1 ($stream) must be of type resource, false given
ftell(): Argument #1 ($stream) must be of type resource, false given
rewind(): Argument #1 ($stream) must be of type resource, false given
fflush(): Argument #1 ($stream) must be of type resource, false given
fclose(): Argument #1 ($stream) must be of type resource, null given
fgets(): Argument #1 ($stream) must be of type resource, null given
fwrite(): Argument #1 ($stream) must be of type resource, null given
feof(): Argument #1 ($stream) must be of type resource, null given
fread(): Argument #1 ($stream) must be of type resource, null given
stream_get_contents(): Argument #1 ($stream) must be of type resource, null given
fseek(): Argument #1 ($stream) must be of type resource, null given
ftell(): Argument #1 ($stream) must be of type resource, null given
rewind(): Argument #1 ($stream) must be of type resource, null given
fflush(): Argument #1 ($stream) must be of type resource, null given
fclose(): Argument #1 ($stream) must be of type resource, int given
fgets(): Argument #1 ($stream) must be of type resource, int given
fwrite(): Argument #1 ($stream) must be of type resource, int given
feof(): Argument #1 ($stream) must be of type resource, int given
fread(): Argument #1 ($stream) must be of type resource, int given
stream_get_contents(): Argument #1 ($stream) must be of type resource, int given
fseek(): Argument #1 ($stream) must be of type resource, int given
ftell(): Argument #1 ($stream) must be of type resource, int given
rewind(): Argument #1 ($stream) must be of type resource, int given
fflush(): Argument #1 ($stream) must be of type resource, int given
fclose(): Argument #1 ($stream) must be of type resource, string given
fgets(): Argument #1 ($stream) must be of type resource, string given
fwrite(): Argument #1 ($stream) must be of type resource, string given
feof(): Argument #1 ($stream) must be of type resource, string given
fread(): Argument #1 ($stream) must be of type resource, string given
stream_get_contents(): Argument #1 ($stream) must be of type resource, string given
fseek(): Argument #1 ($stream) must be of type resource, string given
ftell(): Argument #1 ($stream) must be of type resource, string given
rewind(): Argument #1 ($stream) must be of type resource, string given
fflush(): Argument #1 ($stream) must be of type resource, string given
fclose(): Argument #1 ($stream) must be of type resource, array given
fgets(): Argument #1 ($stream) must be of type resource, array given
fwrite(): Argument #1 ($stream) must be of type resource, array given
feof(): Argument #1 ($stream) must be of type resource, array given
fread(): Argument #1 ($stream) must be of type resource, array given
stream_get_contents(): Argument #1 ($stream) must be of type resource, array given
fseek(): Argument #1 ($stream) must be of type resource, array given
ftell(): Argument #1 ($stream) must be of type resource, array given
rewind(): Argument #1 ($stream) must be of type resource, array given
fflush(): Argument #1 ($stream) must be of type resource, array given
fclose(): Argument #1 ($stream) must be of type resource, stdClass given
fgets(): Argument #1 ($stream) must be of type resource, stdClass given
fwrite(): Argument #1 ($stream) must be of type resource, stdClass given
feof(): Argument #1 ($stream) must be of type resource, stdClass given
fread(): Argument #1 ($stream) must be of type resource, stdClass given
stream_get_contents(): Argument #1 ($stream) must be of type resource, stdClass given
fseek(): Argument #1 ($stream) must be of type resource, stdClass given
ftell(): Argument #1 ($stream) must be of type resource, stdClass given
rewind(): Argument #1 ($stream) must be of type resource, stdClass given
fflush(): Argument #1 ($stream) must be of type resource, stdClass given
"##
    );
}

/// A stream argument whose static type is no resource is left to the run, as php does; directory,
/// process and copy functions name their own parameter.
#[test]
fn test_stream_arguments_proven_wrong_still_compile() {
    let source = r##"<?php
function s1($x) { return fgets($x); } function s2($x) { return fwrite($x, "a"); } function s3($x) { return fclose($x); }
function s4($x) { return feof($x); } function s5($x) { return stream_get_contents($x); } function s6($x) { return fread($x, 1); }
function none() { return false; }
$a = [1]; $o = new stdClass; $n = null; $i = $argc; $s = "q$argc"; $d = 1.5 * $argc;
foreach ([
    fn() => s1(false),
    fn() => s2(5),
    fn() => s3("x"),
    fn() => s4([1]),
    fn() => s5(new stdClass),
    fn() => s6(null),
    fn() => fgets(none()),
    fn() => fwrite($a, "x"),
    fn() => feof($o),
    fn() => fclose($n),
    fn() => fread($i, 2),
    fn() => fgets($s),
    fn() => fflush($d),
    fn() => stream_copy_to_stream($i, $i),
    fn() => ftruncate($s, 1),
    fn() => fstat($i),
    fn() => flock($i, LOCK_EX),
    fn() => fgetc($i),
    fn() => fpassthru($i),
    fn() => stream_get_meta_data($i),
    fn() => fputcsv($i, [1]),
    fn() => stream_set_blocking($i, true),
    fn() => stream_get_line($i, 3),
    fn() => stream_isatty($s)] as $f) { try { var_dump($f()); } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
$h = fopen("php://memory", "w+"); fwrite($h, "abc"); rewind($h); var_dump(fgets($h)); fclose($h);
$i = $argc > 5 ? fopen("php://memory", "r") : false;
foreach ([
    fn() => readdir($i),
    fn() => closedir($i),
    fn() => rewinddir($i),
    fn() => pclose($i),
    fn() => stream_get_line($i, 3),
    fn() => stream_isatty($i),
    fn() => get_resource_id($i)] as $f) { try { var_dump($f()); } catch (TypeError|ArgumentCountError $e) { echo $e->getMessage(), "\n"; } }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"fgets(): Argument #1 ($stream) must be of type resource, false given
fwrite(): Argument #1 ($stream) must be of type resource, int given
fclose(): Argument #1 ($stream) must be of type resource, string given
feof(): Argument #1 ($stream) must be of type resource, array given
stream_get_contents(): Argument #1 ($stream) must be of type resource, stdClass given
fread(): Argument #1 ($stream) must be of type resource, null given
fgets(): Argument #1 ($stream) must be of type resource, false given
fwrite(): Argument #1 ($stream) must be of type resource, array given
feof(): Argument #1 ($stream) must be of type resource, stdClass given
fclose(): Argument #1 ($stream) must be of type resource, null given
fread(): Argument #1 ($stream) must be of type resource, int given
fgets(): Argument #1 ($stream) must be of type resource, string given
fflush(): Argument #1 ($stream) must be of type resource, float given
stream_copy_to_stream(): Argument #1 ($from) must be of type resource, int given
ftruncate(): Argument #1 ($stream) must be of type resource, string given
fstat(): Argument #1 ($stream) must be of type resource, int given
flock(): Argument #1 ($stream) must be of type resource, int given
fgetc(): Argument #1 ($stream) must be of type resource, int given
fpassthru(): Argument #1 ($stream) must be of type resource, int given
stream_get_meta_data(): Argument #1 ($stream) must be of type resource, int given
fputcsv(): Argument #1 ($stream) must be of type resource, int given
stream_set_blocking(): Argument #1 ($stream) must be of type resource, int given
stream_get_line(): Argument #1 ($stream) must be of type resource, int given
stream_isatty(): Argument #1 ($stream) must be of type resource, string given
string(3) "abc"
readdir(): Argument #1 ($dir_handle) must be of type resource or null, false given
closedir(): Argument #1 ($dir_handle) must be of type resource or null, false given
rewinddir(): Argument #1 ($dir_handle) must be of type resource or null, false given
pclose(): Argument #1 ($handle) must be of type resource, false given
stream_get_line(): Argument #1 ($stream) must be of type resource, false given
stream_isatty(): Argument #1 ($stream) must be of type resource, false given
get_resource_id(): Argument #1 ($resource) must be of type resource, false given
"##
    );
}

/// A named argument is checked like a positional one, in any order.
#[test]
fn test_named_arguments_meet_the_same_checks() {
    let source = r##"<?php
class T { public function __construct(public ?Closure $p = null) {} }
class V { public function __construct(?Closure $p = null) {} }
function k(?Closure $p = null) {}
$c = ['B', 'left'];
foreach ([
    fn() => new T(p: $c),
    fn() => new V(p: $c),
    fn() => k(p: $c),
    fn() => new V(p: [1]),
    fn() => new T(p: 5)] as $f) try { $f(); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
$x = $argc > 5 ? null : 5;
class T2 { public function __construct(public ?Closure $p = null, int $q = 1) {} }
function k2(Closure|null $p = null, ?callable $c = null) { return 1; }
foreach ([
    fn() => new Exception('a', previous: $x),
    fn() => new T2(q: 2, p: $x),
    fn() => k2(c: $x),
    fn() => k2(c: 'strlen', p: $x),
    fn() => new T2(p: fn() => 1),
    fn() => (new T2(q: 3, p: fn() => 8))->p->__invoke()] as $f) try { $r = $f(); echo is_object($r) ? get_class($r) : $r, "\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"T::__construct(): Argument #1 ($p) must be of type ?Closure, array given, called in F on line 7
V::__construct(): Argument #1 ($p) must be of type ?Closure, array given, called in F on line 8
k(): Argument #1 ($p) must be of type ?Closure, array given, called in F on line 9
V::__construct(): Argument #1 ($p) must be of type ?Closure, array given, called in F on line 10
T::__construct(): Argument #1 ($p) must be of type ?Closure, int given, called in F on line 11
Exception::__construct(): Argument #3 ($previous) must be of type ?Throwable, int given
T2::__construct(): Argument #1 ($p) must be of type ?Closure, int given, called in F on line 17
k2(): Argument #2 ($c) must be of type ?callable, int given, called in F on line 18
k2(): Argument #1 ($p) must be of type ?Closure, int given, called in F on line 19
T2
8
"##
    );
}

/// `BcMath\Number + object` and a non-Stringable object in `string ...$values` throw when they run.
#[test]
fn test_unsupported_operands_and_variadic_strings_throw() {
    let source = r##"<?php
class Other {} class Value {}
function many(string ...$values): string { return ''; }
foreach ([
    fn() => new BcMath\Number(1) + new Other(),
    fn() => new Other() * new BcMath\Number(1),
    fn() => many(new Value()),
    fn() => many("a", new Value())] as $f) try { echo $f(), "\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"Unsupported operand types: BcMath\Number + Other
Unsupported operand types: Other * BcMath\Number
many(): Argument #1 must be of type string, Value given, called in F on line 7
many(): Argument #2 must be of type string, Value given, called in F on line 8
"##
    );
}

/// Each call of a `callable` parameter names its own line and lists its own arguments in the
/// trace, although the check and the refusal are shared; array shapes no scope could call are
/// refused at the call too.
#[test]
fn test_callable_checks_are_shared_by_every_site() {
    let source = r##"<?php
namespace App;
function one(callable $f, int $n = 3) { return 'ok'; }
function opt(string $s, ?callable $f = null) { return 'ok'; }
class K {
    public function m(callable $f) { return 'ok'; }
    public static function s(callable $f) { return 'ok'; }
    private static function hidden() { return 1; }
}
$values = ['nope', 42, null, 1.5, true, [1, 2], ['x'], [1, 'm'], ['a' => 1, 'b' => 2], new \stdClass, 'strlen', [new K, 'm'], 'App\K::s'];
foreach ($values as $v) {
    $calls = [
        fn() => one($v),
        fn() => one($v, 7),
        fn() => opt('s', $v),
        fn() => opt(f: $v, s: 'q'),
        fn() => (new K)->m($v),
        fn() => K::s($v),
    ];
    foreach ($calls as $call) {
        try { echo $call(), "\n"; } catch (\TypeError $e) {
            echo $e->getMessage(), ' @', $e->getLine(), "\n", explode("\n", $e->getTraceAsString())[0], "\n";
        }
    }
}
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(out.success, "the program failed: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"App\one(): Argument #1 ($f) must be of type callable, string given, called in F on line 13 @3
#0 F(13): App\one('nope')
App\one(): Argument #1 ($f) must be of type callable, string given, called in F on line 14 @3
#0 F(14): App\one('nope', 7)
App\opt(): Argument #2 ($f) must be of type ?callable, string given, called in F on line 15 @4
#0 F(15): App\opt('s', 'nope')
App\opt(): Argument #2 ($f) must be of type ?callable, string given, called in F on line 16 @4
#0 F(16): App\opt('q', 'nope')
App\K::m(): Argument #1 ($f) must be of type callable, string given, called in F on line 17 @6
#0 F(17): App\K->m('nope')
App\K::s(): Argument #1 ($f) must be of type callable, string given, called in F on line 18 @7
#0 F(18): App\K::s('nope')
App\one(): Argument #1 ($f) must be of type callable, int given, called in F on line 13 @3
#0 F(13): App\one(42)
App\one(): Argument #1 ($f) must be of type callable, int given, called in F on line 14 @3
#0 F(14): App\one(42, 7)
App\opt(): Argument #2 ($f) must be of type ?callable, int given, called in F on line 15 @4
#0 F(15): App\opt('s', 42)
App\opt(): Argument #2 ($f) must be of type ?callable, int given, called in F on line 16 @4
#0 F(16): App\opt('q', 42)
App\K::m(): Argument #1 ($f) must be of type callable, int given, called in F on line 17 @6
#0 F(17): App\K->m(42)
App\K::s(): Argument #1 ($f) must be of type callable, int given, called in F on line 18 @7
#0 F(18): App\K::s(42)
App\one(): Argument #1 ($f) must be of type callable, null given, called in F on line 13 @3
#0 F(13): App\one(NULL)
App\one(): Argument #1 ($f) must be of type callable, null given, called in F on line 14 @3
#0 F(14): App\one(NULL, 7)
ok
ok
App\K::m(): Argument #1 ($f) must be of type callable, null given, called in F on line 17 @6
#0 F(17): App\K->m(NULL)
App\K::s(): Argument #1 ($f) must be of type callable, null given, called in F on line 18 @7
#0 F(18): App\K::s(NULL)
App\one(): Argument #1 ($f) must be of type callable, float given, called in F on line 13 @3
#0 F(13): App\one(1.5)
App\one(): Argument #1 ($f) must be of type callable, float given, called in F on line 14 @3
#0 F(14): App\one(1.5, 7)
App\opt(): Argument #2 ($f) must be of type ?callable, float given, called in F on line 15 @4
#0 F(15): App\opt('s', 1.5)
App\opt(): Argument #2 ($f) must be of type ?callable, float given, called in F on line 16 @4
#0 F(16): App\opt('q', 1.5)
App\K::m(): Argument #1 ($f) must be of type callable, float given, called in F on line 17 @6
#0 F(17): App\K->m(1.5)
App\K::s(): Argument #1 ($f) must be of type callable, float given, called in F on line 18 @7
#0 F(18): App\K::s(1.5)
App\one(): Argument #1 ($f) must be of type callable, true given, called in F on line 13 @3
#0 F(13): App\one(true)
App\one(): Argument #1 ($f) must be of type callable, true given, called in F on line 14 @3
#0 F(14): App\one(true, 7)
App\opt(): Argument #2 ($f) must be of type ?callable, true given, called in F on line 15 @4
#0 F(15): App\opt('s', true)
App\opt(): Argument #2 ($f) must be of type ?callable, true given, called in F on line 16 @4
#0 F(16): App\opt('q', true)
App\K::m(): Argument #1 ($f) must be of type callable, true given, called in F on line 17 @6
#0 F(17): App\K->m(true)
App\K::s(): Argument #1 ($f) must be of type callable, true given, called in F on line 18 @7
#0 F(18): App\K::s(true)
App\one(): Argument #1 ($f) must be of type callable, array given, called in F on line 13 @3
#0 F(13): App\one(Array)
App\one(): Argument #1 ($f) must be of type callable, array given, called in F on line 14 @3
#0 F(14): App\one(Array, 7)
App\opt(): Argument #2 ($f) must be of type ?callable, array given, called in F on line 15 @4
#0 F(15): App\opt('s', Array)
App\opt(): Argument #2 ($f) must be of type ?callable, array given, called in F on line 16 @4
#0 F(16): App\opt('q', Array)
App\K::m(): Argument #1 ($f) must be of type callable, array given, called in F on line 17 @6
#0 F(17): App\K->m(Array)
App\K::s(): Argument #1 ($f) must be of type callable, array given, called in F on line 18 @7
#0 F(18): App\K::s(Array)
App\one(): Argument #1 ($f) must be of type callable, array given, called in F on line 13 @3
#0 F(13): App\one(Array)
App\one(): Argument #1 ($f) must be of type callable, array given, called in F on line 14 @3
#0 F(14): App\one(Array, 7)
App\opt(): Argument #2 ($f) must be of type ?callable, array given, called in F on line 15 @4
#0 F(15): App\opt('s', Array)
App\opt(): Argument #2 ($f) must be of type ?callable, array given, called in F on line 16 @4
#0 F(16): App\opt('q', Array)
App\K::m(): Argument #1 ($f) must be of type callable, array given, called in F on line 17 @6
#0 F(17): App\K->m(Array)
App\K::s(): Argument #1 ($f) must be of type callable, array given, called in F on line 18 @7
#0 F(18): App\K::s(Array)
App\one(): Argument #1 ($f) must be of type callable, array given, called in F on line 13 @3
#0 F(13): App\one(Array)
App\one(): Argument #1 ($f) must be of type callable, array given, called in F on line 14 @3
#0 F(14): App\one(Array, 7)
App\opt(): Argument #2 ($f) must be of type ?callable, array given, called in F on line 15 @4
#0 F(15): App\opt('s', Array)
App\opt(): Argument #2 ($f) must be of type ?callable, array given, called in F on line 16 @4
#0 F(16): App\opt('q', Array)
App\K::m(): Argument #1 ($f) must be of type callable, array given, called in F on line 17 @6
#0 F(17): App\K->m(Array)
App\K::s(): Argument #1 ($f) must be of type callable, array given, called in F on line 18 @7
#0 F(18): App\K::s(Array)
App\one(): Argument #1 ($f) must be of type callable, array given, called in F on line 13 @3
#0 F(13): App\one(Array)
App\one(): Argument #1 ($f) must be of type callable, array given, called in F on line 14 @3
#0 F(14): App\one(Array, 7)
App\opt(): Argument #2 ($f) must be of type ?callable, array given, called in F on line 15 @4
#0 F(15): App\opt('s', Array)
App\opt(): Argument #2 ($f) must be of type ?callable, array given, called in F on line 16 @4
#0 F(16): App\opt('q', Array)
App\K::m(): Argument #1 ($f) must be of type callable, array given, called in F on line 17 @6
#0 F(17): App\K->m(Array)
App\K::s(): Argument #1 ($f) must be of type callable, array given, called in F on line 18 @7
#0 F(18): App\K::s(Array)
App\one(): Argument #1 ($f) must be of type callable, stdClass given, called in F on line 13 @3
#0 F(13): App\one(Object(stdClass))
App\one(): Argument #1 ($f) must be of type callable, stdClass given, called in F on line 14 @3
#0 F(14): App\one(Object(stdClass), 7)
App\opt(): Argument #2 ($f) must be of type ?callable, stdClass given, called in F on line 15 @4
#0 F(15): App\opt('s', Object(stdClass))
App\opt(): Argument #2 ($f) must be of type ?callable, stdClass given, called in F on line 16 @4
#0 F(16): App\opt('q', Object(stdClass))
App\K::m(): Argument #1 ($f) must be of type callable, stdClass given, called in F on line 17 @6
#0 F(17): App\K->m(Object(stdClass))
App\K::s(): Argument #1 ($f) must be of type callable, stdClass given, called in F on line 18 @7
#0 F(18): App\K::s(Object(stdClass))
ok
ok
ok
ok
ok
ok
ok
ok
ok
ok
ok
ok
ok
ok
ok
ok
ok
ok
"##
    );
}

/// A local unset on every path still compiles; the call ends the program like php.
#[test]
fn test_calling_an_unset_local_is_an_uncaught_error() {
    let source = r##"<?php $f = fn() => 1; if ($argc > 1) { unset($f); } else { unset($f); } $f();
"##;
    let out = compile_and_run_capture_merged(source);
    assert!(!out.success, "the program must fail: {}", out.stdout);
    assert_eq!(
        strip_script_paths(&out.stdout),
        r##"
Warning: Undefined variable $f in F on line 1

Fatal error: Uncaught Error: Value of type null is not callable in F:1
Stack trace:
#0 {main}
  thrown in F on line 1
"##
    );
}

/// An uncaught stream `TypeError` carries its file, line and trace and ends with php's status.
#[test]
fn test_uncaught_stream_type_error_has_a_trace() {
    let source = "<?php\nfunction z($x) { fgets($x); }\nz(false);\n";
    let out = compile_and_run_capture_merged(source);
    assert_eq!(out.status.code(), Some(255), "{}", out.stdout);
    let report = strip_script_paths(&out.stdout);
    assert!(
        report.contains("Uncaught TypeError: fgets(): Argument #1 ($stream) must be of type resource, false given in F:2\nStack trace:\n")
            && report.contains(" F(3): z(false)\n")
            && report.contains("  thrown in F on line 2"),
        "unexpected report: {report}"
    );
}
