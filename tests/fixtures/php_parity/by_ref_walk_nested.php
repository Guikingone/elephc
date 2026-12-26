<?php
class A { public int $n = 2; public $arr = [1]; }
function d4($m) { foreach ($m as &$x) { if (is_object($x) || is_array($x)) { foreach ($x as &$y) { if (is_int($y)) $y = -$y; } unset($y); } } unset($x); return $m; }
$p = new A; $p->arr = new A; echo json_encode(d4($p)), "\n";
echo json_encode(d4([1, [2], new A])), "\n";
