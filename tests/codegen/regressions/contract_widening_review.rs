//! Purpose:
//! Regression tests for the call shapes the shared builtin contracts were widened to accept: each
//! one used to compile and then answer something other than php, or to stop codegen.
//!
//! Called from:
//! - `cargo test` through Rust's test harness (`tests/codegen/regressions.rs`).
//!
//! Key details:
//! - Every expected string was captured from `php -n` (8.5.10).

use super::*;

/// `htmlspecialchars()`'s `$double_encode` honoured through a named argument and through a spread.
///
/// The prelude rewrite that keeps valid character references used to fire only for four
/// positional arguments, so the other two spellings of the same call double-encoded.
#[test]
fn test_htmlspecialchars_double_encode_named_and_spread() {
    let out = compile_and_run(
        r#"<?php
echo htmlspecialchars('&amp; &foo;', ENT_QUOTES, 'UTF-8', double_encode: false), "\n";
echo htmlspecialchars('&amp; <b>', double_encode: false), "\n";
$args = ['&amp; &nbsp;', ENT_QUOTES, 'UTF-8', false];
echo htmlspecialchars(...$args), "\n";
echo htmlspecialchars('&amp;', double_encode: true), "\n";
"#,
    );
    assert_eq!(out, "&amp; &amp;foo;\n&amp; &lt;b&gt;\n&amp; &nbsp;\n&amp;amp;\n");
}

/// `fgetcsv()`'s `$length` bounds the first line read, and `0`/`null` mean no bound.
///
/// The long-form helper declared the parameter and never read it.
#[test]
fn test_fgetcsv_length_bounds_the_line() {
    let out = compile_and_run(
        r#"<?php
$f = fopen('php://memory', 'w+');
fwrite($f, "alpha,beta\nx,y\n");
rewind($f);
echo json_encode(@fgetcsv($f, 4, ",", '"')), "\n";
echo json_encode(@fgetcsv($f, 4, ",", '"', "\\")), "\n";
echo json_encode(@fgetcsv($f, 0, ",", '"', "\\")), "\n";
"#,
    );
    assert_eq!(out, "[\"alph\"]\n[\"a\",\"be\"]\n[\"ta\"]\n");
}

/// `array_column()` binds its named arguments to php's parameter names in the three-argument form.
#[test]
fn test_array_column_named_arguments_with_index_key() {
    let out = compile_and_run(
        r#"<?php
$rows = [['id' => 1, 'name' => 'a'], ['id' => 2, 'name' => 'b']];
echo json_encode(array_column($rows, index_key: 'name', column_key: 'id')), "\n";
echo json_encode(array_column($rows, 'id', index_key: 'name')), "\n";
"#,
    );
    assert_eq!(out, "{\"a\":1,\"b\":2}\n{\"a\":1,\"b\":2}\n");
}

/// The user-comparator set functions refuse a non-array operand with php's TypeError, whatever its
/// position (php 8.5 words: `array_intersect_uassoc(): Argument #2 must be of type array, int given`).
///
/// The operand is a runtime value so the check is php's runtime one; too few arguments is a compile
/// error here (an arity refusal every builtin shares), so it is not part of this program.
#[test]
fn test_user_comparator_set_functions_validate_their_arguments() {
    let out = compile_and_run(
        r#"<?php
$n = $argc > 5 ? [1] : 42;
foreach ([
    fn() => array_intersect_uassoc(['k' => 1], $n, 'strcmp'),
    fn() => array_uintersect_uassoc(['k' => 1], ['k' => 1], $n, 'strcmp', 'strcmp'),
] as $call) {
    try {
        $call();
    } catch (Throwable $e) {
        echo get_class($e), ': ', $e->getMessage(), "\n";
    }
}
"#,
    );
    assert_eq!(
        out,
        concat!(
            "TypeError: array_intersect_uassoc(): Argument #2 must be of type array, int given\n",
            "TypeError: array_uintersect_uassoc(): Argument #3 must be of type array, int given\n",
        )
    );
}

/// A folded operand past the second keeps php's argument number whether it is an expression
/// (evaluated exactly once) or a resource (php names every resource just "resource").
#[test]
fn test_user_comparator_set_operands_past_the_second_report_their_position() {
    let out = compile_and_run(
        r#"<?php
$n = $argc > 5 ? [1] : 42;
$calls = 0;
function bad() { global $calls; $calls++; return $GLOBALS['argc'] > 5 ? [1] : 'str'; }
$r = fopen('php://memory', 'r');
foreach ([
    fn() => array_udiff_uassoc(['k' => 1], ['k' => 1], bad(), 'strcmp', 'strcmp'),
    fn() => array_diff_ukey(['k' => 1], ['k' => 1], $r, 'strcmp'),
    fn() => array_udiff(['k' => 'a'], ['k' => 'a'], $n, 'strcmp'),
    fn() => array_udiff(['k' => 'a'], ['k' => 'a'], ['k' => 'a'], 'strcmp'),
] as $call) {
    try { echo json_encode($call()), "\n"; } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
}
echo $calls, "\n";
"#,
    );
    assert_eq!(
        out,
        concat!(
            "TypeError: array_udiff_uassoc(): Argument #3 must be of type array, string given\n",
            "TypeError: array_diff_ukey(): Argument #3 must be of type array, resource given\n",
            "TypeError: array_udiff(): Argument #3 must be of type array, int given\n",
            "[]\n",
            "1\n",
        )
    );
}

/// `readfile()`'s `$use_include_path` and `$context` compile and leave the read unchanged.
#[test]
fn test_readfile_accepts_include_path_and_context() {
    let out = compile_and_run(
        r#"<?php
$d = sys_get_temp_dir() . '/elx' . getmypid();
mkdir($d);
file_put_contents("$d/a", "hi");
echo readfile("$d/a", false), "\n";
echo readfile("$d/a", false, null), "\n";
unlink("$d/a");
rmdir($d);
"#,
    );
    assert_eq!(out, "hi2\nhi2\n");
}

/// Evaluated `passthru($command, &$result_code)` writes the exit status through the caller's cell.
///
/// The one-argument handler was the only one, so the widened contract turned php's catchable
/// ArgumentCountError into a runtime fatal.
#[test]
fn test_eval_passthru_writes_the_result_code() {
    let _eval = with_eval();
    let out = compile_and_run(
        r#"<?php
$code = -1;
eval('passthru("printf hi", $code); echo "|", $code;');
eval('passthru("exit 3", $code); echo "|", $code;');
"#,
    );
    assert_eq!(out, "hi|0|3");
}

/// Evaluated `stream_socket_server()` writes `$error_code` and `$error_message` like php.
#[test]
fn test_eval_stream_socket_server_writes_its_error_outputs() {
    let _eval = with_eval();
    let out = compile_and_run(
        r#"<?php
$code = -1;
$message = 'x';
eval('$s = stream_socket_server("tcp://127.0.0.1:0", $code, $message); echo is_resource($s) ? "r" : "f", "|", $code, "|", $message, "|";');
eval('$s = @stream_socket_server("tcp://203.0.113.1:80", $code, $message); echo $s === false ? "f" : "r", "|", $code > 0 ? "e" : "z", "|", str_contains($message, "os error") ? "raw" : "plain";');
"#,
    );
    assert_eq!(out, "r|0||f|e|plain");
}

/// A keyed array literal returned by a closure may hold `$this->method()` whose declared return
/// is a class: the closure's `$this` is a boxed `mixed` slot, so the value is a boxed `mixed`
/// and the literal's storage must be too (it was stamped with the class and the store failed
/// with "hash_set_value value PHP type Mixed").
#[test]
fn test_closure_returning_a_keyed_literal_of_a_this_method_call_compiles() {
    let out = compile_and_run(
        r#"<?php
final class Req { public function __construct(public array $q = []) {} }
class Rt {
    public function resolve(string $t): Req { return new Req(['t' => $t]); }
    public function arrow(): array { $c = fn() => [1 => $this->resolve('a')]; return $c(); }
    public function plain(): array { $c = function () { return ['k' => $this->resolve('b')]; }; return $c(); }
}
$rt = new Rt();
echo $rt->arrow()[1]->q['t'], $rt->plain()['k']->q['t'];
"#,
    );
    assert_eq!(out, "ab");
}
