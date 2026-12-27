<?php
class Shape { public $n = 3; function n() { return $this->n; } } class Other { public $z = 9; }
function f(Shape ...$r) { $t = 0; foreach ($r as $s) $t += $s->n(); return $t; }
function g(int ...$r) { return array_sum($r); }
function h($a, int ...$r) { return array_sum($r); }
function o(?Shape ...$r) { return count($r); }
class M { function __construct(Shape ...$r) { echo count($r), "c\n"; } static function s(string ...$r) { return implode('|', $r); } function i(array ...$r) { return count($r); } }
function pick(int $i) { return [new Shape, new Other, "x", 5, null, "7", [1]][$i]; }
function t(callable $c) { try { echo $c(), "\n"; } catch (TypeError $e) { echo explode(', called in', $e->getMessage())[0], "\n"; } }
$n = $argc - 1;
t(fn() => f(pick($n), pick($n)));
t(fn() => f(pick($n), pick($n + 1)));
t(fn() => f(pick($n + 2)));
t(fn() => f(pick($n + 4)));
t(fn() => o(pick($n + 4), pick($n)));
t(fn() => o(pick($n + 4), pick($n + 1)));
t(fn() => g(1, pick($n + 5)));
t(fn() => g(1, pick($n + 2)));
t(fn() => h(1, 2, pick($n + 2)));
t(fn() => h(1, 2, pick($n + 4)));
t(function () use ($n) { new M(pick($n), pick($n + 3)); });
t(fn() => M::s("a", pick($n + 3)));
t(fn() => M::s("a", pick($n + 6)));
t(fn() => (new M)->i([1], pick($n + 6)));
t(fn() => (new M)->i([1], pick($n + 3)));
t(fn() => f(a: pick($n), b: pick($n + 1)));
t(fn() => f(new Shape, ...[pick($n)]));
t(fn() => f(pick($n + 1), ...[pick($n)]));
t(fn() => f(pick($n), ...[pick($n), pick($n + 3)]));
function u(Shape|int ...$r) { return count($r); }
t(fn() => u(pick($n), pick($n + 3)));
t(fn() => u(pick($n), pick($n + 1)));
function q(object ...$r) { return count($r); }
t(fn() => q(pick($n), pick($n + 1)));
t(fn() => q(pick($n), pick($n), pick($n + 3)));
