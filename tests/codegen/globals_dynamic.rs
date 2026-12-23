//! Purpose:
//! End-to-end tests for computed-key `$GLOBALS[$name]` reads and writes (php 8.1+).
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected output was produced by `php -n` on the same fixture.

use crate::support::*;

/// Reads, assignments, compound operators, `??=`, `++`/`--`, `isset`, `unset`, and nested
/// writes through computed `$GLOBALS` keys behave like php's.
#[test]
fn test_computed_globals_key_reads_and_writes_match_php() {
    let out = compile_and_run(
        r#"
<?php
$a = 1;
$s = 'x';
$arr = [1, 2];
$n = 5;
$u = 'gone';
function writes(string $name, string $other) {
    $GLOBALS[$name] = 10;
    $GLOBALS[$other] .= 'y';
    $GLOBALS['n'] = $GLOBALS['n'] + 1;
    $GLOBALS[$name] += 5;
    $GLOBALS[$name]++;
    ++$GLOBALS[$name];
    $GLOBALS[$name]--;
    echo $GLOBALS[$name], "\n";
    echo isset($GLOBALS[$name]) ? "set" : "unset", "\n";
    echo isset($GLOBALS['nope_' . $name]) ? "set" : "unset", "\n";
    $GLOBALS[$name . '_fresh'] = 'created';
    echo $GLOBALS[$name . '_fresh'], "\n";
    $GLOBALS['arr'][] = 3;
    $GLOBALS[$name . 'arr'] = [1];
    $v = $GLOBALS[$name] = 77;
    echo $v, "\n";
    $GLOBALS[$other] ??= 'never';
    $GLOBALS[$name . 'l'] ??= 'dflt'; echo $GLOBALS['al'], "\n";
    unset($GLOBALS['u']);
    $k = 'a';
    unset($GLOBALS[$k]);
    echo isset($GLOBALS[$k]) ? "a set" : "a unset", "\n";
}
writes('a', 's');
var_dump($a ?? 'a-null', $s, $n, $late ?? 'no-late');
function nested(string $k) {
    $GLOBALS[$k][] = 9;
    $GLOBALS[$k]['x'] = 8;
    echo json_encode($GLOBALS[$k]), "\n";
    echo $GLOBALS[$k]['x'], "\n";
    $GLOBALS[$k . 'new']['deep'] = 1;
    echo json_encode($GLOBALS[$k . 'new']), "\n";
}
$list = [1];
nested('list');
echo json_encode($list), "\n";
echo $arr[2], count($arr), "\n";
"#,
    );
    assert_eq!(
        out,
        "16\nset\nunset\ncreated\n77\ndflt\na unset\nstring(6) \"a-null\"\nstring(2) \"xy\"\nint(6)\nstring(7) \"no-late\"\n{\"0\":1,\"1\":9,\"x\":8}\n8\n{\"deep\":1}\n{\"0\":1,\"1\":9,\"x\":8}\n33\n"
    );
}

/// `$GLOBALS['k'] = &$v` rebinds the global `k` to `$v`'s reference cell: readers through
/// `global $k` and `$GLOBALS['k']` see `$v`, writes through either alias reach `$v`, and
/// unsetting one alias leaves the other. Expected output produced by `php -n`.
#[test]
fn test_globals_element_reference_assignment_matches_php() {
    let out = compile_and_run(
        r#"<?php
$v = 1;
$k = 100;
$GLOBALS['k'] = &$v;
function read_k() { global $k; return $k; }
function write_k($x) { global $k; $k = $x; }
echo read_k(), " ", $GLOBALS['k'], " ", $k, " ", $v, "\n";
$v = 2;
echo read_k(), " ", $GLOBALS['k'], " ", $k, "\n";
write_k(3);
echo $v, " ", $k, "\n";
$GLOBALS['k'] = 4;
echo $v, " ", $k, " ", read_k(), "\n";
$k = 5;
echo $v, " ", $GLOBALS['k'], "\n";
unset($k);
echo isset($k) ? "set" : "unset", " ", $v, " ", read_k() === null ? "null" : "x", "\n";
$w = 'w';
$GLOBALS['fresh'] = &$w;
$w .= '!';
echo $fresh, "\n";
$fresh = 'z';
echo $w, "\n";
function show() { global $fresh; echo $fresh, "\n"; }
show();
"#,
    );
    assert_eq!(out, "1 1 1 1\n2 2 2\n3 3\n4 4 4\n5 5\nunset 5 null\nw!\nz\nz\n");
}

/// `$GLOBALS[$name] = &$v` with a run-time key, and `$GLOBALS['k'] = &$local` from a function
/// frame whose local outlives the call through the global. Expected output from `php -n`.
#[test]
fn test_globals_reference_assignment_with_a_runtime_key_and_a_local_source_matches_php() {
    let out = compile_and_run(
        r#"<?php
$v = 1;
$name = 'k';
$GLOBALS[$name] = &$v;
function read_k() { global $k; return $k; }
echo read_k(), " ", $k, " ", $v, "\n";
$v = 2;
echo read_k(), " ", $k, "\n";
$k = 3;
echo $v, " ", read_k(), "\n";
function local_source() {
    $x = 'q';
    $GLOBALS['loc'] = &$x;
    $x .= '!';
    return $x;
}
echo local_source(), "\n";
echo $loc, "\n";
$loc = 'changed';
function read_loc() { return $GLOBALS['loc']; }
echo read_loc(), "\n";
function dynamic_local($n) {
    $y = 10;
    $GLOBALS[$n] = &$y;
    $y++;
}
dynamic_local('dyn');
echo $dyn, "\n";
$dyn = 50;
function read_dyn() { global $dyn; return $dyn; }
echo read_dyn(), "\n";
"#,
    );
    assert_eq!(out, "1 1 1\n2 2\n3 3\nq!\nq!\nchanged\n11\n50\n");
}

/// A global no code spells is bound by reference too: the run-time table entry holds the
/// caller's cell, so a read, a write and an `unset` of the entry go through it, from the top level
/// and from a function whose local outlives the call. Expected output produced by `php -n`.
#[test]
fn test_globals_reference_assignment_to_an_unspelled_global_matches_php() {
    let out = compile_and_run(
        r#"<?php
$n = 'dyn' . $argc;
$v = 1;
$GLOBALS[$n] = &$v;
$v = 5;
echo $GLOBALS[$n], "\n";
$GLOBALS[$n] = 6;
echo $v, "\n";
function f($argc) {
    $m = 'fx' . $argc;
    $w = 10;
    $GLOBALS[$m] = &$w;
    $w = 11;
    echo $GLOBALS[$m], "\n";
    $GLOBALS[$m] = 12;
    echo $w, "\n";
}
f($argc);
$k = 'fx1';
echo $GLOBALS[$k], "\n";
unset($GLOBALS[$n]);
$v = 7;
echo isset($GLOBALS[$n]) ? "set" : "gone", " ", $v, "\n";
"#,
    );
    assert_eq!(out, "5\n6\n11\n12\n12\ngone 7\n");
}

/// A reference to an undefined variable stored into a property creates it quietly (no
/// `Undefined variable` warning), and `var_dump` marks an array element or property that is a
/// reference with `&`. Expected output produced by `php -n`.
#[test]
fn test_var_dump_marks_reference_slots_and_a_property_reference_is_quiet() {
    let out = compile_and_run(
        r#"<?php
$o = new stdClass();
$o->p = &$value;
var_dump($o);
$x = 1;
$arr = [1, 2];
$arr[0] = &$x;
var_dump($arr);
class B { public $q = 5; }
$b = new B();
$y = 7;
$b->q = &$y;
var_dump($b);
"#,
    );
    assert_eq!(
        out,
        "object(stdClass)#1 (1) {\n  [\"p\"]=>\n  &NULL\n}\narray(2) {\n  [0]=>\n  &int(1)\n  [1]=>\n  int(2)\n}\nobject(B)#2 (1) {\n  [\"q\"]=>\n  &int(7)\n}\n"
    );
}

/// A builtin string argument read from a `mixed` global stays in the global: the argument check
/// releases only what it was handed, never the storage it read.
#[test]
fn test_string_builtins_do_not_free_the_mixed_global_they_read() {
    let out = compile_and_run(r#"<?php
$p = str_repeat("abcdefgh", 4);
if ($argc > 100) { $p = 1; }
function show(): void { global $p; echo bin2hex($p), "|", strlen($p), "|", $p, "\n"; }
show();
show();
echo bin2hex($p), "|", bin2hex($p), "\n";
"#);
    let text = "abcdefgh".repeat(4);
    let hex = "6162636465666768".repeat(4);
    let line = format!("{hex}|32|{text}\n");
    assert_eq!(out, format!("{line}{line}{hex}|{hex}\n"));
}

/// Verifies a declared scalar variadic converts each collected argument as a scalar parameter
/// does: a numeric string bound to `int ...$items` used to be stored as its pointer, and a
/// non-numeric one must raise `TypeError`.
#[test]
fn test_scalar_variadics_coerce_each_argument() {
    let out = compile_and_run(
        r#"<?php
function v(int ...$items) { return $items[0] + $items[1]; }
function f(float ...$items) { return $items[0] + 1; }
function s(string ...$items) { return $items[0] . "x"; }
function b(bool ...$items) { return $items[0] ? "t" : "f"; }
function mix(array $a) { return v(...$a); }
$m = json_decode('["7", 8, "abc"]');
echo v("3", 4), " ", f("3.5"), " ", s(12), " ", b("0"), "\n";
echo v($m[0], $m[1]), "\n";
try { v($m[2], 1); } catch (TypeError $e) { echo get_class($e), "\n"; }
echo mix(["5", "6"]), "\n";
"#,
    );

    assert_eq!(out, "7 4.5 12x f\n15\nTypeError\n11\n");
}

/// Verifies a variadic declared with a nullable scalar or a scalar union converts each collected
/// argument, and that a refused one is named by its position without a parameter name.
#[test]
fn test_nullable_and_union_variadics_coerce_and_number_each_argument() {
    let out = compile_and_run(
        r#"<?php
function ni(?int ...$x) { return json_encode($x); }
function un(int|string ...$x) { return json_encode($x); }
function ub(int|false ...$x) { return json_encode($x); }
function one(int $a, int ...$x) { return $a . json_encode($x); }
echo ni("3", null, 4.0), un("3", 4, 2.0, true), ub("3", false), one("1", "2", 3), "\n";
$x = $argc > 9 ? "1" : "x";
try { ni(1, 2, $x); } catch (TypeError $e) { echo explode(", called", $e->getMessage())[0], "\n"; }
try { one(1, 2, $x); } catch (TypeError $e) { echo explode(", called", $e->getMessage())[0], "\n"; }
try { ub(1, ...[[]]); } catch (TypeError $e) { echo explode(", called", $e->getMessage())[0], "\n"; }
"#,
    );

    assert_eq!(
        out,
        "[3,null,4][\"3\",4,2,1][3,false]1[2,3]\n\
         ni(): Argument #3 must be of type ?int, string given\n\
         one(): Argument #3 must be of type int, string given\n\
         ub(): Argument #2 must be of type int|false, array given\n"
    );
}
