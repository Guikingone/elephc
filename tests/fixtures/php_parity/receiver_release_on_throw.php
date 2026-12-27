<?php
class G { public array $items; public $a = 1; function __destruct() { echo "d\n"; } }
function rd(mixed $box): void {
    $box = new G();
    try { $x = $box->items; } catch (Error $error) { echo "c\n"; }
    $box = null; $error = null; echo "e\n";
}
function rf(mixed $box): void {
    $box = new G(); $box->items = [1, 2, [3]];
    foreach ($box->items as $k => &$v) { if (is_int($v)) $v += 10; else $v[] = 4; } unset($v);
    echo json_encode($box->items), "\n"; $box = null; echo "e\n";
}
function rg(mixed $box): void {
    $box = new G();
    try { foreach ($box->items as &$v) {} } catch (Error $error) { echo "c\n"; }
    $error = null; $box = null; echo "e\n";
}
function rh(mixed $box): void {
    $box = new G();
    try { foreach ($box->items as $v) {} } catch (Error $error) { echo "c\n"; }
    $error = null; $box = null; echo "e\n";
}
rd(1); rf(1); rg(1); rh(1);
