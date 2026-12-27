<?php
error_reporting(E_ALL & ~E_DEPRECATED);
interface Shape {} class Sq implements Shape { public $n = 1; }
class V { function s(string ...$q) { return implode(',', $q); } function i(int ...$q) { return array_sum($q); } function o(Shape ...$q) { return count($q) . $q[0]->n; } function a(array ...$q) { return count($q[0]); }
 function cl(Closure ...$q) { return $q[0](); } function f(float ...$q) { return $q; } function it(iterable ...$q) { $n = 0; foreach ($q as $x) foreach ($x as $y) $n += $y; return $n; } function b(bool ...$q) { return $q; } function ca(callable ...$q) { return count($q); }
 function r(int $a, string|int ...$q) { return $q; } }
function one(object $o, string $m, mixed $v) { return $o->$m($v); }
function many(object $o, string $m, mixed ...$v) { return $o->$m(...$v); }
function cuf(object $o, string $m, mixed $v, mixed $w) { return call_user_func([$o, $m], $v, $w); }
$v = new V;
for ($k = 0; $k < 3; $k++) {
 foreach ([['s', str_repeat('ab', $k + 2)], ['s', 5], ['i', '7'], ['i', $k], ['o', new Sq], ['a', [1, 2, $k]], ['cl', fn() => $k], ['f', 3], ['it', [1, 2]], ['it', new ArrayIterator([4, 5])], ['b', 'x'], ['ca', 'strlen'], ['ca', fn() => 1], ['r', 4], ['i', 'zz'], ['s', []], ['o', $v], ['cl', 'strlen'], ['it', 4]] as [$m, $x]) {
  foreach (['one' => fn() => one($v, $m, $x), 'many' => fn() => many($v, $m, $x, $x), 'cuf' => fn() => cuf($v, $m, $x, $x)] as $l => $c)
   try { echo $l, $m, ' ', json_encode($c()), "\n"; } catch (TypeError $e) { echo $l, $m, ' ', str_replace(__FILE__, "F", $e->getMessage()), $e->getLine(), "\n"; }
 }
}
