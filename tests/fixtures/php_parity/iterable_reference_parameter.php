<?php
class ExplicitIterableMethods {
    public function left(iterable &$items): void {
        $count = 0; foreach ($items as $unused) { $count++; } echo $count;
    }
    public function right(iterable &$items): void {
        $count = 0; foreach ($items as $unused) { $count++; } echo $count; $items = new ArrayObject([1]);
    }
}
class ExplicitIterableHolder { public iterable $items = [1, 2]; }
function explicitIterableCaller(bool $left): void {
    $writer = new ExplicitIterableMethods(); $method = $left ? 'left' : 'right';
    $array = [1, 2]; $object = new ArrayObject([1, 2]);
    try { $writer->$method($array); } catch (Error $error) { echo count($array); }
    try { $writer->$method($object); } catch (Error $error) { echo count($object); }
    $holder = new ExplicitIterableHolder(); $alias =& $holder->items;
    $writer->$method($alias); echo gettype($holder->items), count($holder->items);
    try { $alias = 5; } catch (TypeError $e) { echo $e->getMessage(); }
}
explicitIterableCaller($argc > 0);
explicitIterableCaller($argc > 5);
echo "\n";
function f(iterable &$i) { $n = 0; foreach ($i as $x) $n++; echo $n; $i = [1,2,3]; }
class H2 { public iterable $p = [1,2]; public static iterable $s = [1]; public function m(iterable &$i) { $i = new ArrayIterator([9]); } }
$a = [1]; f($a); echo count($a); $o = new ArrayObject([1,2]); f($o); echo gettype($o);
$h = new H2; f($h->p); echo count($h->p); $r = &$h->p; f($r); $h->m($r); echo get_class($h->p); $h->m($a); echo get_class($a);
$f = 'f'; $b = ['x' => 1]; $f($b); echo count($b); $m = 'm'; $h->$m($b); echo get_class($b);
echo "\n", H2::$s[0]; f(H2::$s); echo count(H2::$s), "\n";

function kept(iterable $items): iterable { return $items; }
function swapped(iterable $input, bool $swap): iterable {
    $items = kept($input);
    if ($swap) {
        turned($items);
    }
    foreach ($items as $k => $v) {
        echo $k, '=', $v, ' ';
    }
    return $items;
}
function turned(iterable &$items): void {
    $items = is_array($items) ? new ArrayIterator($items) : iterator_to_array($items);
}
foreach ([[1, 2], new ArrayIterator(['a' => 3])] as $input) {
    foreach ([false, true] as $swap) {
        echo get_debug_type(swapped($input, $swap)), "\n";
    }
}
$list = [4, 5];
turned($list);
echo get_debug_type($list), count($list), "\n";
