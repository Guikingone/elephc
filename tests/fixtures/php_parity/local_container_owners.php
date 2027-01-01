<?php
class Box { public $v = 1; public $w = [1, 2]; }
class R {
    public static function pairs($m) { $o = []; foreach ($m as $id => [$c, $w]) { $o[$id] = $w; } return $o; }
    public function own($m) { $o = []; foreach ($m as $id => [$c, $w]) { $o[$id] = $w; } return $o; }
    public static function pick($m, $n) { $o = []; foreach ($m as $id => [$c, $w]) { $o[$id] = $w; } return $n > 2 ? $o : []; }
    public static function text($m) { $o = ''; foreach ($m as $id => [$c, $w]) { $o = $c; } return $o; }
    public static function both($m) { $o = []; foreach ($m as $id => [$c, $w]) { $o[$id] = $w; } $p = $o; if (count($o) > 9) { return $p; } return $o; }
    public static function rebuild($ids, $proto, $deep) {
        $objects = [];
        foreach ($ids as $id) { $objects[$id] = clone $proto; }
        foreach ($ids as $id) { if ($deep) { $r = &$objects[$id]; $r = null; unset($r); } }
        foreach ($ids as $id) { $objects[$id] = clone $proto; $objects[] = $id; }
        return $objects;
    }
    private static $info = [];
    private static $hooks = [];
    // The nested `??=` and the callable of unknown signature leave `$objects` a slot that may or
    // may not hold a reference cell at the first loop's writes.
    public static function hydrate($ids, $names, $proto) {
        $objects = [];
        foreach ($ids as $k => $id) {
            self::$info['n' . $id][0] ??= false;
            $objects[$k] = clone $proto;
        }
        foreach ($names as $name => $p) {
            (self::$hooks[$name] ??= 'ref' === $name ? function ($p, &$o) { $o['seen'] = $p; } : function ($p, $o) { return count($o); })($p, $objects);
            $objects[$name] = $p;
        }
        return $objects;
    }
    public static function promote($ids, $proto, $deep) {
        $objects = [];
        foreach ($ids as $id) { $objects[$id] = clone $proto; }
        if ($deep) { $alias = &$objects; $alias['last'] = $proto; }
        foreach ($ids as $id) { $objects[$id] = clone $proto; }
        foreach ($ids as $id) { $objects['k'.$id] = [$id]; unset($objects[$id]); }
        return $objects;
    }
}
function leaked(callable $f) {
    $f(); $f();
    $before = memory_get_usage();
    for ($i = 0; $i < 200; $i++) { $f(); }
    return memory_get_usage() - $before > 2000 ? 'leaks ' . (memory_get_usage() - $before) : 'balanced';
}
$m = [['P', 0], ['P', 0], [$argc > 5 ? 'Q' : 'P', 0]];
$ids = range(0, 20 + $argc);
$proto = new Box;
$r = new R;
echo 'static: ', leaked(function () use ($m) { R::pairs($m); }), "\n";
echo 'instance: ', leaked(function () use ($m, $r) { $r->own($m); }), "\n";
echo 'ternary: ', leaked(function () use ($m, $argc) { R::pick($m, $argc); R::pick($m, 7); }), "\n";
echo 'text: ', leaked(function () use ($m) { R::text($m); }), "\n";
echo 'both: ', leaked(function () use ($m) { R::both($m); }), "\n";
echo 'elements: ', leaked(function () use ($ids, $proto) { R::rebuild($ids, $proto, false); R::rebuild($ids, $proto, true); }), "\n";
echo 'promoted: ', leaked(function () use ($ids, $proto) { R::promote($ids, $proto, false); R::promote($ids, $proto, true); }), "\n";
echo 'hydrated: ', leaked(function () use ($ids, $proto) { R::hydrate($ids, ['a' => [1]], $proto); R::hydrate($ids, ['ref' => [1], 'b' => 2], $proto); }), "\n";
echo json_encode(R::hydrate([1, 2], ['a' => 1, 'ref' => [1], 'b' => 2], $proto)), "\n";
$a = R::promote([1, 2], $proto, true); $b = R::pairs($m); $c = R::rebuild([1, 2], $proto, true);
echo json_encode([$a, $b, $c, $r->own($m), R::both($m), R::text($m), R::pick($m, 7)]), "\n";
