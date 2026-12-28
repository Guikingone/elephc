<?php
class Q { function __construct(public int $z = 0) {} }
class R2 { public $n; function __construct(array $a, string $s = 'd', ?int $q = null) { $this->n = [$a, $s, $q]; } }
class V { public $n; function __construct(int ...$n) { $this->n = $n; } }
function id(mixed $x): mixed { return $x; }
function t(callable $c) { try { echo json_encode($c()), "\n"; } catch (Throwable $e) { echo get_class($e), ' ', $e->getLine(), ' ', str_replace(__FILE__, 'F', $e->getMessage()), "\n"; } }
t(fn() => (new ReflectionClass('Q'))->newInstance('5'));
t(fn() => (new ReflectionClass('Q'))->newInstance('x'));
t(fn() => (new ReflectionClass('Q'))->newInstance([1]));
t(fn() => (new ReflectionClass('Q'))->newInstanceArgs(['x']));
t(fn() => (new ReflectionClass('R2'))->newInstance('x'));
t(fn() => (new ReflectionClass('R2'))->newInstance([1], [2]));
t(fn() => (new ReflectionClass('R2'))->newInstance([1], 5, '6'));
t(fn() => (new ReflectionClass('R2'))->newInstance(q: 'x', a: []));
t(fn() => (new ReflectionClass('V'))->newInstance('1', 'x'));
t(function () { $c = id('Q'); return new $c('x'); });
t(function () { $c = id('R2'); return new $c([1], [2]); });
t(fn() => (new ReflectionClass('ArrayObject'))->newInstance('x'));
class R5 { public $n; function __construct(string $s, int $q = 1) { $this->n = [$s, $q]; } }
class R6 { public $n; function __construct(string $s, ?int $q = null) { $this->n = [$s, $q]; } }
function g2(string $s, ?int $q = null) { return $s; }
t(function () { $c = id('R2'); return new $c([1], [2]); });
t(function () { $c = id('R5'); return new $c([2]); });
t(function () { $c = id('R6'); return new $c([2]); });
t(function () { $c = id('R6'); return new $c([2], 5); });
t(function () { $c = id('g2'); return $c([2]); });
