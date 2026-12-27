<?php
class T {
 function i(int $q) { return $q; } function ni(?int $q = null) { return $q; } function s(string $q, int $z = 3) { return $q; }
 function u(int|string $q) { return $q; } function d(DateTime $q) { return 1; } function a(array $q) { return $q; } function o(object $q) { return 1; }
 function it(iterable $q) { return 1; } function ca(callable $q) { return 1; } function b(bool $q) { return $q; } function f(float $q) { return $q; }
}
function i(int $q) { return $q; } function s(string $q, int $z = 3) { return $q; } function d(DateTime $q) { return 1; } function a(array $q) { return $q; }
function show(string $l, callable $r) { try { echo $l, ' ', json_encode($r()), "\n"; } catch (Throwable $e) { echo $l, ' ', get_class($e), ' ', str_replace(__FILE__, 'F', $e->getMessage()), ' ', $e->getLine(), "\n"; } }
function viaMethod(object $o, string $m, mixed $v) { return $o->$m($v); }
function viaMethodTmp(object $o, string $m, array $v) { return $o->$m($v[0]); }
function viaFn(string $f, mixed $v) { return $f($v); }
function viaArr(array $f, mixed $v) { return $f($v); }
function viaCuf(callable $f, mixed $v) { return call_user_func($f, $v); }
function viaCufa(callable $f, mixed $v) { return call_user_func_array($f, [$v]); }
foreach ([null, 'zz', '12', 4.0, [1], true, new stdClass] as $n => $v) {
  foreach (['i','ni','s','u','d','a','o','it','ca','b','f'] as $m) {
    show("m$n$m", fn() => viaMethod(new T, $m, $v));
    show("t$n$m", fn() => viaMethodTmp(new T, $m, [$v]));
    show("r$n$m", fn() => viaArr([new T, $m], $v));
    show("c$n$m", fn() => viaCuf([new T, $m], $v));
    show("C$n$m", fn() => viaCufa([new T, $m], $v));
  }
  foreach (['i','s','d','a'] as $m) { show("f$n$m", fn() => viaFn($m, $v)); show("g$n$m", fn() => viaCuf($m, $v)); }
}
