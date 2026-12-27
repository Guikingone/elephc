<?php
error_reporting(E_ALL & ~E_DEPRECATED);
interface Shape {} class Sq implements Shape {} class Str1 { function __toString() { return 'S'; } }
class V {
 function va(array ...$q) { return count($q); } function vd(Shape ...$q) { return count($q); } function vu(int|string ...$q) { return $q; }
 function vc(callable ...$q) { return count($q); } function vo(object ...$q) { return count($q); }
 function sh(Shape $q) { return 1; } function un(Shape|array|null $q) { return is_array($q) ? 'arr' : 1; } function cs(callable|string $q) { return 1; }
 function nc(?callable $q) { return $q === null; } function fs(float|string $q) { return $q; } function ib(int|bool $q) { return $q; } function fa(int|false $q) { return $q; }
 function cl(Closure $q) { return $q(); } function it(?iterable $q = null) { return 1; } function ns(string|null|int $q = null) { return $q; } function two(int $a, array $b) { return $b; }
 function se(self $q) { return 1; }
}
function show(string $l, callable $r) { try { echo $l, ' ', json_encode($r()), "\n"; } catch (Throwable $e) { echo $l, ' ', get_class($e), ' ', str_replace(__FILE__, 'F', $e->getMessage()), ' ', $e->getLine(), "\n"; } }
function viaM(object $o, string $m, mixed $v) { return $o->$m($v); }
function via2(object $o, string $m, mixed $v) { return $o->$m([], $v); }
function viaC(array $f, array $a) { return call_user_func_array($f, $a); }
$vals = [null, 'zz', '12', '1.5', 4.0, 4.5, [1], ['k' => 2], true, false, new stdClass, new Sq, new Str1, fn() => 7, 'strlen', new V, 9];
foreach ($vals as $n => $v) {
  foreach (['va','vd','vu','vc','vo','sh','un','cs','nc','fs','ib','fa','cl','it','ns','se'] as $m) {
    show("m$n$m", fn() => viaM(new V, $m, $v));
    show("C$n$m", fn() => viaC([new V, $m], [$v]));
  }
  show("2$n", fn() => via2(new V, 'va', $v));
}
// typed containers
$i = [5, 6]; $s = ['a', 'b']; $f = [1.5, 2.5]; $aa = [[1], [2]]; $oo = [new Sq, new Sq];
foreach (['va','vd','vu','vo','sh','un','cs','fs','ib','it','ns'] as $m) {
  show("i$m", fn() => call_user_func_array([new V, $m], $i)); show("s$m", fn() => call_user_func_array([new V, $m], $s));
  show("f$m", fn() => call_user_func_array([new V, $m], $f)); show("a$m", fn() => call_user_func_array([new V, $m], $aa)); show("o$m", fn() => call_user_func_array([new V, $m], $oo));
}
show('two', fn() => call_user_func_array([new V, 'two'], [1, 2])); show('named', fn() => call_user_func_array([new V, 'two'], ['b' => 3, 'a' => 1]));
