//! Purpose:
//! `str_replace()`, `str_ireplace()`, `substr_replace()` and `preg_replace()` take php's
//! `array|string` operands whatever their static shape (elephc-ijje).
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected output is `php -n` 8.5.10 on the same source.
//! - Sources covered: properties, parameters, locals, constants, elements, call results,
//!   nullable and mixed values, direct, first-class-callable and unpacked calls.

use crate::support::*;

/// Runs `source` with heap debugging and checks php's output and a clean heap.
fn assert_clean_output(source: &str, expected: &str) {
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, expected, "{}", out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Weak-mode calls over every operand shape answer what php answers.
#[test]
fn test_array_or_string_operands_of_the_replace_builtins() {
    assert_clean_output(r##"<?php
class L {
    private array $o = ['(', 'a'];
    private array $c = [')', 'b'];
    private $untyped = ['x'];
    private ?array $n = null;
    private array $subj = ['k' => '(a', 'j' => 'a('];
    private mixed $m = 'a';
    const S = ['a', 'b'];
    function props(string $s) {
        var_dump(str_replace($this->o, $this->c, $s), str_ireplace($this->o, $this->c, strtoupper($s)));
        var_dump(str_replace($this->o, $this->c, $this->subj));
        var_dump(str_replace($this->untyped, $this->m, 'xx'), substr_replace($this->subj, $this->o, 1, 1));
        var_dump(str_replace($this->n ?? [], 'z', $s));
    }
}
function mx(mixed $v): mixed { return $v; }
function params(array $search, array $replace, string $subject) { var_dump(str_replace($search, $replace, $subject), substr_replace($subject, 'Q', 1, 1)); }
function mixedParams(mixed $search, mixed $replace, mixed $subject) { var_dump(str_replace($search, $replace, $subject), str_ireplace($search, $replace, $subject)); }
function nullable(?array $s = null, ?string $t = null) { var_dump(str_replace($s ?? 'a', 'b', $t ?? 'aaa')); }
(new L())->props('(a(');
params(['a'], ['b'], 'banana');
mixedParams(['a','n'], ['1','2'], 'banana');
mixedParams('a', 'x', ['k'=>'aa', 'z'=>5]);
$s = ['a', 'b']; $r = ['1', '2']; var_dump(str_replace($s, $r, 'abc'));
var_dump(str_replace(L::S, $r, 'abc'));
$nest = ['s' => ['a'], 'r' => ['z']]; var_dump(str_replace($nest['s'], $nest['r'], 'aaa'));
function gs(): array { return ['a']; }
function gm(): mixed { return 'aaa'; }
var_dump(str_replace(gs(), gs(), gm()), str_replace('a', 'b', gm()), substr_replace(gm(), 'X', 1, 0));
var_dump(str_replace(mx(['a','b']), mx('z'), mx('abab'), $count)); var_dump($count);
var_dump(str_ireplace(mx('A'), mx('z'), mx(['x'=>'aA', 'y'=>'b']), $count2)); var_dump($count2);
var_dump(substr_replace(mx(['abc','def']), mx('X'), 1, 1), substr_replace(mx('Hello'), mx('J'), 0, 1), substr_replace(mx('abc'), mx(['1','2']), 1));
var_dump(substr_replace(mx(['a'=>'abc','b'=>'def']), mx(['1','2']), mx([0,1]), mx([1,0])), substr_replace(mx(['abc', 5, null]), mx('X'), 1));
var_dump(preg_replace(mx('/a/'), mx('b'), mx(['k'=>'aa'])), preg_replace(mx(['/a/','/b/']), mx(['b','c']), mx('ab')), preg_replace_callback(mx('/a/'), fn($x) => 'z', mx(['aa','b'])));
function t(callable $f) { try { var_dump($f()); } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } }
t(fn() => str_replace(mx('a'), mx(['x']), mx('aaa')));
t(fn() => str_replace(mx('a'), mx('b'), mx(new stdClass)));
t(fn() => str_replace(mx(new stdClass), mx('b'), mx('x')));
t(fn() => substr_replace(mx('abc'), mx('X'), mx([0]), 1));
t(fn() => substr_replace(mx('abc'), mx('X'), 1, mx([0])));
$f = str_replace(...); var_dump($f(['a'], ['b'], 'aaa'), $f('a', 'b', ['aa']), $f(mx(['a']), mx('c'), mx('aaa')));
$g = substr_replace(...); var_dump($g('abc', 'X', 1), $g(mx(['abc']), mx('X'), 1));
var_dump(array_map('str_replace', ['a'], ['b'], ['aaa']));
var_dump(str_replace(search: mx(['a']), replace: 'n', subject: mx('aaa')));
var_dump(substr_replace(string: mx(['abc']), replace: 'n', offset: 1));
var_dump(str_replace(...[mx('a'), 'b', mx(['aaa'])]));
"##, r##"string(3) ")b)"
string(3) ")b)"
array(2) {
  ["k"]=>
  string(2) ")b"
  ["j"]=>
  string(2) "b)"
}
string(2) "aa"
array(2) {
  ["k"]=>
  string(2) "(("
  ["j"]=>
  string(2) "aa"
}
string(3) "(a("
string(6) "bbnbnb"
string(6) "bQnana"
string(6) "b12121"
string(6) "b12121"
array(2) {
  ["k"]=>
  string(2) "xx"
  ["z"]=>
  string(1) "5"
}
array(2) {
  ["k"]=>
  string(2) "xx"
  ["z"]=>
  string(1) "5"
}
string(3) "12c"
string(3) "12c"
string(3) "zzz"
string(3) "aaa"
string(3) "bbb"
string(4) "aXaa"
string(4) "zzzz"
int(4)
array(2) {
  ["x"]=>
  string(2) "zz"
  ["y"]=>
  string(1) "b"
}
int(2)
array(2) {
  [0]=>
  string(3) "aXc"
  [1]=>
  string(3) "dXf"
}
string(5) "Jello"
string(2) "a1"
array(2) {
  ["a"]=>
  string(3) "1bc"
  ["b"]=>
  string(4) "d2ef"
}
array(3) {
  [0]=>
  string(2) "aX"
  [1]=>
  string(2) "5X"
  [2]=>
  string(1) "X"
}
array(1) {
  ["k"]=>
  string(2) "bb"
}
string(2) "cc"
array(2) {
  [0]=>
  string(2) "zz"
  [1]=>
  string(1) "b"
}
TypeError: str_replace(): Argument #2 ($replace) must be of type string when argument #1 ($search) is a string
TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
TypeError: str_replace(): Argument #1 ($search) must be of type array|string, stdClass given
TypeError: substr_replace(): Argument #3 ($offset) cannot be an array when working on a single string
TypeError: substr_replace(): Argument #4 ($length) cannot be an array when working on a single string
string(3) "bbb"
array(1) {
  [0]=>
  string(2) "bb"
}
string(3) "ccc"
string(2) "aX"
array(1) {
  [0]=>
  string(2) "aX"
}
array(1) {
  [0]=>
  string(3) "bbb"
}
string(3) "nnn"
array(1) {
  [0]=>
  string(2) "an"
}
array(1) {
  [0]=>
  string(3) "bbb"
}
"##);
}

/// A `strict_types` file refuses scalars the same way while still taking arrays.
#[test]
fn test_array_or_string_operands_under_strict_types() {
    assert_clean_output(r##"<?php
declare(strict_types=1);
function mx(mixed $v): mixed { return $v; }
class P { private array $o = ['(']; private array $c = [')']; function run(string $s) { var_dump(str_replace($this->o, $this->c, $s), substr_replace($this->o, 'x', 0)); } }
(new P())->run('(');
function t(callable $f) { try { var_dump($f()); } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } }
class S { function __toString(): string { return 'a'; } }
t(fn() => str_replace(mx(['a','b']), mx(['1','2']), mx(['k'=>'ab'])));
t(fn() => str_replace(mx(1), 'b', 'x'));
t(fn() => str_replace('a', mx(2), 'x'));
t(fn() => str_replace('a', 'b', mx(3)));
t(fn() => str_replace('a', 'b', mx(null)));
t(fn() => str_replace('a', 'b', mx(new S)));
t(fn() => str_replace('a', 'b', mx(true)));
t(fn() => str_ireplace(mx(1.5), 'b', 'x'));
t(fn() => str_replace(1, 'b', 'x'));
t(fn() => str_replace('a', 'b', 5));
t(fn() => substr_replace(mx(12), 'b', 0));
t(fn() => substr_replace('abc', mx(1), 0));
t(fn() => substr_replace('abc', 'x', mx('1')));
t(fn() => substr_replace('abc', 'x', 0, mx('1')));
t(fn() => substr_replace(mx(['abc']), mx(['x']), mx([1]), mx(null)));
t(fn() => preg_replace(mx('/a/'), 'b', mx(['aa'])));
t(fn() => preg_replace(mx(1), 'b', 'x'));
t(fn() => preg_replace('/a/', mx(1), 'a'));
t(fn() => preg_replace('/a/', 'b', mx(5)));
t(fn() => preg_replace_callback(mx('/a/'), fn($m) => 'z', mx(['aa'])));
t(fn() => str_replace(mx(['a']), 'x', 'aaa', $c));
"##, r##"string(1) ")"
array(1) {
  [0]=>
  string(1) "x"
}
array(1) {
  ["k"]=>
  string(2) "12"
}
TypeError: str_replace(): Argument #1 ($search) must be of type array|string, int given
TypeError: str_replace(): Argument #2 ($replace) must be of type array|string, int given
TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, int given
TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, null given
TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, S given
TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, true given
TypeError: str_ireplace(): Argument #1 ($search) must be of type array|string, float given
TypeError: str_replace(): Argument #1 ($search) must be of type array|string, int given
TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, int given
TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, int given
TypeError: substr_replace(): Argument #2 ($replace) must be of type array|string, int given
TypeError: substr_replace(): Argument #3 ($offset) must be of type array|int, string given
TypeError: substr_replace(): Argument #4 ($length) must be of type array|int|null, string given
array(1) {
  [0]=>
  string(2) "ax"
}
array(1) {
  [0]=>
  string(2) "bb"
}
TypeError: preg_replace(): Argument #1 ($pattern) must be of type array|string, int given
TypeError: preg_replace(): Argument #2 ($replacement) must be of type array|string, int given
TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, int given
array(1) {
  [0]=>
  string(2) "zz"
}
string(3) "xxx"
"##);
}
