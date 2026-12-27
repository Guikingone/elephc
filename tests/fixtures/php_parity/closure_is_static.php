<?php
class K {
    static function sm() { return [function () { return 1; }, static fn() => 2, fn() => 3]; }
    function m() { return [function () { return $this; }, static function () {}, fn() => 1]; }
}
function f() {}
$a = function () {}; $b = static function () {}; $c = static fn() => 1;
$all = ['a' => $a, 'b' => $b, 'c' => $c, 'f' => f(...), 'strlen' => strlen(...), 'sm' => K::sm(...), 'm' => (new K)->m(...)];
foreach (K::sm() as $i => $x) $all["sm$i"] = $x;
foreach ((new K)->m() as $i => $x) $all["m$i"] = $x;
foreach ($all as $k => $x) { $r = new ReflectionFunction($x); echo $k, '=', var_export($r->isStatic(), true), ' '; }
echo var_export((new ReflectionFunction('f'))->isStatic(), true), "\n";
