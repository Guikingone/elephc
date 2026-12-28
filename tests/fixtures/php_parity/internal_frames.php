<?php
class A { function m(int $x) { throw new Exception("m$x"); } }
class H { private readonly \ReflectionFunction $r; private readonly \ReflectionMethod $m; private \ReflectionClass $c;
 function __construct(callable $f, $m) { $this->r = new ReflectionFunction($f(...)); $this->m = new ReflectionMethod('A', $m); $this->c = new ReflectionClass(strtoupper('b')); }
 function go($w, ...$a) { return match($w) { 0 => $this->r->invoke(...$a), 1 => $this->r->invokeArgs($a), 2 => $this->m->invoke(new A, ...$a), 3 => $this->m->invokeArgs(new A, $a), 4 => $this->c->newInstance(...$a), 5 => $this->c->newInstanceArgs($a) }; } }
class B { function __construct($z) { throw new Exception("ctor"); } }
$h = new H(function (int $q) { throw new LogicException("c$q"); }, $argc > 0 ? 'm' : 'x');
for ($i = 0; $i < 6; $i++) try { $h->go($i, 7); } catch (Throwable $e) { echo get_class($e), $e->getLine(), "\n", str_replace(__FILE__, 'FILE', $e->getTraceAsString()), "\n"; }
function sorted(array $a) { usort($a, function ($x, $y) { throw new Exception('usort'); }); return $a; }
foreach ([fn() => sorted([2, 'a']), fn() => array_rand(array_slice([1], $argc)), fn() => array_combine(array_slice([1], $argc), [1, 2])] as $call) {
    try { $call(); } catch (Throwable $e) { echo $e->getMessage(), "\n", str_replace(__FILE__, 'FILE', $e->getTraceAsString()), "\n"; }
}
