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

/// Named, spread, callable and first-class forms bind the operands as a direct call does.
#[test]
fn test_replace_builtins_bind_alike_through_every_call_form() {
    assert_clean_output(r##"<?php
set_error_handler(function (int $n, string $m, string $f, int $l): bool { echo "[$n $m @$l] "; return true; });
function mx(mixed $v): mixed { return $v; }
function show(string $tag, callable $f): void {
    echo $tag, ' ';
    try { echo json_encode($f()), "\n"; } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
}
$cases = ['list' => ['a', 'b'], 'str' => 'a', 'int' => 1, 'null' => null, 'obj' => new stdClass];
foreach ($cases as $k => $v) {
    show("named-s $k", fn() => str_replace(subject: mx($v), search: mx('a'), replace: 'z'));
    show("named-su $k", fn() => substr_replace(replace: 'z', offset: 1, string: mx($v)));
    show("named-p $k", fn() => preg_replace(subject: mx($v), pattern: '/a/', replacement: 'z'));
    show("fcc-s $k", function () use ($v) { $f = str_replace(...); return $f('a', 'z', $v); });
    show("fcc-search $k", function () use ($v) { $f = str_replace(...); return $f($v, 'z', 'abab'); });
    show("fcc-si $k", function () use ($v) { $f = str_ireplace(...); return $f('A', 'z', mx($v)); });
    show("fcc-su $k", function () use ($v) { $f = substr_replace(...); return $f($v, 'z', 1); });
    show("fcc-p $k", function () use ($v) { $f = preg_replace(...); return $f('/a/', 'z', $v); });
    show("cuf-s $k", fn() => call_user_func('str_replace', 'a', 'z', $v));
    show("cufa-su $k", fn() => call_user_func_array('substr_replace', [$v, 'z', 1]));
    show("map-s $k", fn() => array_map('str_replace', ['a'], ['z'], [$v]));
    show("spread-s $k", fn() => str_replace(...[mx('a'), 'z', mx($v)]));
    show("spread-su $k", fn() => substr_replace(...[mx($v), 'z', 1]));
    show("spread-p $k", fn() => preg_replace(...[mx('/a/'), 'z', mx($v)]));
    show("partial-s $k", fn() => str_replace('a', 'z', ...[mx($v)]));
    show("count-named $k", function () use ($v) { $n = 0; $o = str_replace(search: 'a', replace: 'z', subject: mx($v), count: $n); return [$o, $n]; });
    show("str-callable $k", function () use ($v) { $f = 'str_replace'; return $f('a', 'z', $v); });
}
restore_error_handler();
"##, r##"named-s list ["z","b"]
named-su list ["az","bz"]
named-p list ["z","b"]
fcc-s list ["z","b"]
fcc-search list "zzzz"
fcc-si list ["z","b"]
fcc-su list ["az","bz"]
fcc-p list ["z","b"]
cuf-s list ["z","b"]
cufa-su list ["az","bz"]
map-s list [["z","b"]]
spread-s list ["z","b"]
spread-su list ["az","bz"]
spread-p list ["z","b"]
partial-s list ["z","b"]
count-named list [["z","b"],1]
str-callable list ["z","b"]
named-s str "z"
named-su str "az"
named-p str "z"
fcc-s str "z"
fcc-search str "zbzb"
fcc-si str "z"
fcc-su str "az"
fcc-p str "z"
cuf-s str "z"
cufa-su str "az"
map-s str ["z"]
spread-s str "z"
spread-su str "az"
spread-p str "z"
partial-s str "z"
count-named str ["z",1]
str-callable str "z"
named-s int "1"
named-su int "1z"
named-p int "1"
fcc-s int "1"
fcc-search int "abab"
fcc-si int "1"
fcc-su int "1z"
fcc-p int "1"
cuf-s int "1"
cufa-su int "1z"
map-s int ["1"]
spread-s int "1"
spread-su int "1z"
spread-p int "1"
partial-s int "1"
count-named int ["1",0]
str-callable int "1"
named-s null [8192 str_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @10] ""
named-su null [8192 substr_replace(): Passing null to parameter #1 ($string) of type array|string is deprecated @11] "z"
named-p null [8192 preg_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @12] ""
fcc-s null [8192 str_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @13] ""
fcc-search null [8192 str_replace(): Passing null to parameter #1 ($search) of type array|string is deprecated @14] "abab"
fcc-si null [8192 str_ireplace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @15] ""
fcc-su null [8192 substr_replace(): Passing null to parameter #1 ($string) of type array|string is deprecated @16] "z"
fcc-p null [8192 preg_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @17] ""
cuf-s null [8192 str_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @18] ""
cufa-su null [8192 substr_replace(): Passing null to parameter #1 ($string) of type array|string is deprecated @19] "z"
map-s null [8192 str_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @20] [""]
spread-s null [8192 str_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @21] ""
spread-su null [8192 substr_replace(): Passing null to parameter #1 ($string) of type array|string is deprecated @22] "z"
spread-p null [8192 preg_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @23] ""
partial-s null [8192 str_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @24] ""
count-named null [8192 str_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @25] ["",0]
str-callable null [8192 str_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @26] ""
named-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
named-su obj TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, stdClass given
named-p obj TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
fcc-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
fcc-search obj TypeError: str_replace(): Argument #1 ($search) must be of type array|string, stdClass given
fcc-si obj TypeError: str_ireplace(): Argument #3 ($subject) must be of type array|string, stdClass given
fcc-su obj TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, stdClass given
fcc-p obj TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
cuf-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
cufa-su obj TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, stdClass given
map-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
spread-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
spread-su obj TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, stdClass given
spread-p obj TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
partial-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
count-named obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
str-callable obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
"##);
}

/// The same call forms in a `strict_types` file refuse what php refuses.
#[test]
fn test_replace_builtins_call_forms_under_strict_types() {
    assert_clean_output(r##"<?php declare(strict_types=1);
set_error_handler(function (int $n, string $m, string $f, int $l): bool { echo "[$n $m @$l] "; return true; });
function mx(mixed $v): mixed { return $v; }
function show(string $tag, callable $f): void {
    echo $tag, ' ';
    try { echo json_encode($f()), "\n"; } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
}
$cases = ['list' => ['a', 'b'], 'str' => 'a', 'int' => 1, 'null' => null, 'obj' => new stdClass];
foreach ($cases as $k => $v) {
    show("named-s $k", fn() => str_replace(subject: mx($v), search: mx('a'), replace: 'z'));
    show("named-su $k", fn() => substr_replace(replace: 'z', offset: 1, string: mx($v)));
    show("named-p $k", fn() => preg_replace(subject: mx($v), pattern: '/a/', replacement: 'z'));
    show("fcc-s $k", function () use ($v) { $f = str_replace(...); return $f('a', 'z', $v); });
    show("fcc-search $k", function () use ($v) { $f = str_replace(...); return $f($v, 'z', 'abab'); });
    show("fcc-si $k", function () use ($v) { $f = str_ireplace(...); return $f('A', 'z', mx($v)); });
    show("fcc-su $k", function () use ($v) { $f = substr_replace(...); return $f($v, 'z', 1); });
    show("fcc-p $k", function () use ($v) { $f = preg_replace(...); return $f('/a/', 'z', $v); });
    show("cuf-s $k", fn() => call_user_func('str_replace', 'a', 'z', $v));
    show("cufa-su $k", fn() => call_user_func_array('substr_replace', [$v, 'z', 1]));
    show("map-s $k", fn() => array_map('str_replace', ['a'], ['z'], [$v]));
    show("spread-s $k", fn() => str_replace(...[mx('a'), 'z', mx($v)]));
    show("spread-su $k", fn() => substr_replace(...[mx($v), 'z', 1]));
    show("spread-p $k", fn() => preg_replace(...[mx('/a/'), 'z', mx($v)]));
    show("partial-s $k", fn() => str_replace('a', 'z', ...[mx($v)]));
    show("count-named $k", function () use ($v) { $n = 0; $o = str_replace(search: 'a', replace: 'z', subject: mx($v), count: $n); return [$o, $n]; });
    show("str-callable $k", function () use ($v) { $f = 'str_replace'; return $f('a', 'z', $v); });
}
restore_error_handler();
"##, r##"named-s list ["z","b"]
named-su list ["az","bz"]
named-p list ["z","b"]
fcc-s list ["z","b"]
fcc-search list "zzzz"
fcc-si list ["z","b"]
fcc-su list ["az","bz"]
fcc-p list ["z","b"]
cuf-s list ["z","b"]
cufa-su list ["az","bz"]
map-s list [["z","b"]]
spread-s list ["z","b"]
spread-su list ["az","bz"]
spread-p list ["z","b"]
partial-s list ["z","b"]
count-named list [["z","b"],1]
str-callable list ["z","b"]
named-s str "z"
named-su str "az"
named-p str "z"
fcc-s str "z"
fcc-search str "zbzb"
fcc-si str "z"
fcc-su str "az"
fcc-p str "z"
cuf-s str "z"
cufa-su str "az"
map-s str ["z"]
spread-s str "z"
spread-su str "az"
spread-p str "z"
partial-s str "z"
count-named str ["z",1]
str-callable str "z"
named-s int TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, int given
named-su int TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, int given
named-p int TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, int given
fcc-s int TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, int given
fcc-search int TypeError: str_replace(): Argument #1 ($search) must be of type array|string, int given
fcc-si int TypeError: str_ireplace(): Argument #3 ($subject) must be of type array|string, int given
fcc-su int TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, int given
fcc-p int TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, int given
cuf-s int TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, int given
cufa-su int TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, int given
map-s int ["1"]
spread-s int TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, int given
spread-su int TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, int given
spread-p int TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, int given
partial-s int TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, int given
count-named int TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, int given
str-callable int TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, int given
named-s null TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, null given
named-su null TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, null given
named-p null TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, null given
fcc-s null TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, null given
fcc-search null TypeError: str_replace(): Argument #1 ($search) must be of type array|string, null given
fcc-si null TypeError: str_ireplace(): Argument #3 ($subject) must be of type array|string, null given
fcc-su null TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, null given
fcc-p null TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, null given
cuf-s null TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, null given
cufa-su null TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, null given
map-s null [8192 str_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @20] [""]
spread-s null TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, null given
spread-su null TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, null given
spread-p null TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, null given
partial-s null TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, null given
count-named null TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, null given
str-callable null TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, null given
named-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
named-su obj TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, stdClass given
named-p obj TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
fcc-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
fcc-search obj TypeError: str_replace(): Argument #1 ($search) must be of type array|string, stdClass given
fcc-si obj TypeError: str_ireplace(): Argument #3 ($subject) must be of type array|string, stdClass given
fcc-su obj TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, stdClass given
fcc-p obj TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
cuf-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
cufa-su obj TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, stdClass given
map-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
spread-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
spread-su obj TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, stdClass given
spread-p obj TypeError: preg_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
partial-s obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
count-named obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
str-callable obj TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
"##);
}

/// The `$count` form refuses, deprecates and converts as php does.
#[test]
fn test_replace_builtins_with_count_and_null_operands() {
    assert_clean_output(r##"<?php
set_error_handler(function (int $n, string $m, string $f, int $l): bool { echo "[$n $m @$l] "; return true; });
function mx(mixed $v): mixed { return $v; }
function t(callable $f): void { try { echo json_encode($f()), "\n"; } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; } }
t(function () { $o = str_replace(mx(['a','b']), mx([['n'], 'z']), mx('abab'), $c); return [$o, $c]; });
t(function () { $o = str_replace(mx('a'), mx(['x']), mx('aaa'), $c); return [$o, $c]; });
t(function () { $o = str_replace(mx(['a']), mx('x'), mx([['a'], 'ba']), $c); return [$o, $c]; });
t(function () { $o = str_ireplace(mx(['A']), mx([['n']]), mx(''), $c); return [$o, $c]; });
t(function () { $o = str_replace(mx(null), mx(null), mx(null), $c); return [$o, $c]; });
t(function () { $o = str_replace(mx('a'), mx('b'), mx(new stdClass), $c); return [$o, $c]; });
t(fn() => substr_replace(mx('abc'), mx('X'), mx(null)));
t(fn() => substr_replace(mx(null), mx(null), mx(null), mx(null)));
t(fn() => substr_replace(mx(new stdClass), mx(null), 1));
t(fn() => preg_replace(mx(new stdClass), 'b', 'x'));
t(fn() => preg_replace(mx('/a/'), mx('b'), mx(null)));
t(fn() => preg_replace_callback(mx('/a/'), fn($m) => 'z', mx(null)));
restore_error_handler();
"##, r##"[2 Array to string conversion @5] ["ArrayzArrayz",4]
TypeError: str_replace(): Argument #2 ($replace) must be of type string when argument #1 ($search) is a string
[2 Array to string conversion @7] [["Arrxy","bx"],2]
["",0]
[8192 str_replace(): Passing null to parameter #1 ($search) of type array|string is deprecated @9] [8192 str_replace(): Passing null to parameter #2 ($replace) of type array|string is deprecated @9] [8192 str_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @9] ["",0]
TypeError: str_replace(): Argument #3 ($subject) must be of type array|string, stdClass given
[8192 substr_replace(): Passing null to parameter #3 ($offset) of type array|int is deprecated @11] "X"
[8192 substr_replace(): Passing null to parameter #1 ($string) of type array|string is deprecated @12] [8192 substr_replace(): Passing null to parameter #2 ($replace) of type array|string is deprecated @12] [8192 substr_replace(): Passing null to parameter #3 ($offset) of type array|int is deprecated @12] ""
TypeError: substr_replace(): Argument #1 ($string) must be of type array|string, stdClass given
TypeError: preg_replace(): Argument #1 ($pattern) must be of type array|string, stdClass given
[8192 preg_replace(): Passing null to parameter #3 ($subject) of type array|string is deprecated @15] ""
[8192 preg_replace_callback(): Passing null to parameter #3 ($subject) of type array|string is deprecated @16] ""
"##);
}

/// Twig's `Lexer::checkBrackets()`: typed `array` properties as search and replacement, over a
/// subject destructured from a popped entry, which only exists at run time.
#[test]
fn test_replace_takes_array_properties_over_a_destructured_subject() {
    assert_clean_output(
        r#"<?php
class Lexer {
    private array $openingBrackets = ['{', '(', '['];
    private array $closingBrackets = ['}', ')', ']'];
    private array $brackets = [];
    public function checkBrackets(string $code): void {
        if (\in_array($code, $this->openingBrackets, true)) {
            $this->brackets[] = [$code, 1];
        } elseif (\in_array($code, $this->closingBrackets, true)) {
            [$expect, $lineno] = array_pop($this->brackets);
            if ($code !== str_replace($this->openingBrackets, $this->closingBrackets, $expect)) {
                echo "Unclosed $expect\n";
            } else {
                echo "closed $expect at $lineno\n";
            }
        }
    }
}
$lexer = new Lexer();
foreach (['(', '[', ']', ')', '{', ')'] as $code) {
    $lexer->checkBrackets($code);
}
"#,
        "closed [ at 1\nclosed ( at 1\nUnclosed {\n",
    );
}
