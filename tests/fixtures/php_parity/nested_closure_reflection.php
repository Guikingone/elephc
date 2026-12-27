<?php
class A {
    public $z = 1;
    function unused($c) { return function (int $o) use ($c) { return 1; }; }
    function used() { return function () { return $this->z; }; }
    function nested() { return function () { return function () { return 1; }; }; }
    function nestedStatic() { return static fn ($o) => static fn () => $o; }
    function __destruct() { echo "destroyed\n"; }
}
function show(Closure $f) {
    $r = new ReflectionFunction($f);
    echo $r->name, ' ', $r->getClosureThis() ? get_class($r->getClosureThis()) : 'none', ' ', $r->getClosureScopeClass()->name, "\n";
}
show((new A)->unused('x'));
$held = (new A)->unused('x'); echo "held\n"; $held = null; echo "released\n";
show((new A)->used());
show((new A)->nested()());
show((new A)->nestedStatic()(1));
