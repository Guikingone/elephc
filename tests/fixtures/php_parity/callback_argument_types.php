<?php
function i(int $n) { return $n; }
function d(float $n) { return $n; }
function s(string $n) { return $n; }
function b(bool $n) { return $n; }
function ar(array $n) { return count($n); }
function ii(int $a, int $b) { return $a + $b; }
function p(int $n) { return $n > 1; }
class Q { static function i(int $n) { return $n; } function d(float $n) { return $n; } }
class T { function __toString() { return 't'; } }
function t(callable $c) { try { echo json_encode($c()), "\n"; } catch (TypeError $e) { echo str_replace(__FILE__, 'F', $e->getMessage()), "\n"; } }
t(fn() => array_map('i', ['abc'])); t(fn() => array_map('i', ['12'])); t(fn() => array_map('i', [[1]])); t(fn() => array_map('i', [null])); t(fn() => array_map('i', [new T]));
t(fn() => array_map('d', ['abc'])); t(fn() => array_map('d', ['1.5'])); t(fn() => array_map('d', [3])); t(fn() => array_map('d', [[1]]));
t(fn() => array_map('s', [[1]])); t(fn() => array_map('s', [new T])); t(fn() => array_map('s', [5])); t(fn() => array_map('s', [null]));
t(fn() => array_map('b', [[1]])); t(fn() => array_map('b', ['x'])); t(fn() => array_map('ar', ['x'])); t(fn() => array_map('ar', [3]));
t(fn() => array_map(['Q', 'i'], ['abc'])); t(fn() => array_map([new Q, 'd'], ['abc'])); t(fn() => array_map('Q::i', ['12']));
t(fn() => array_map(i(...), ['abc'])); t(fn() => array_map(fn(int $x) => $x, ['abc'])); t(fn() => array_map(fn(int $x) => $x, ['12'])); t(fn() => array_map(function (float $x) { return $x; }, ['abc']));
t(fn() => array_filter(['abc'], 'p')); t(fn() => array_filter(['1', '2'], 'p')); t(fn() => array_filter(['abc'], fn(int $x) => $x > 1));
t(fn() => array_reduce(['abc'], 'ii', 0)); t(fn() => array_reduce(['1', '2'], 'ii', 0)); t(fn() => array_reduce(['abc'], fn(int $a, int $b) => $a + $b, 0));
$l = ['b', 'a']; t(function () use ($l) { usort($l, 'ii'); return $l; }); $m = ['2', '1']; t(function () use ($m) { usort($m, fn(int $a, int $b) => $a <=> $b); return $m; });
t(fn() => array_map('ii', ['1'], ['a'])); t(fn() => array_map('ii', ['1'], ['2']));
$w = ['abc']; t(function () use ($w) { array_walk($w, 'i'); return $w; }); t(fn() => preg_replace_callback('/a/', fn(int $m) => 'x', 'abc')); t(fn() => array_sum(array_map('i', ['1', '2'])));
t(fn() => array_any(['abc'], 'p')); t(fn() => array_find(['1', '3'], 'p')); t(fn() => iterator_apply(new ArrayIterator([1]), 'i', ['abc']));
