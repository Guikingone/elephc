<?php
class A { public int $n = 2; public $arr = [1]; }
class B { public $arr = [1]; }
class C { public $arr = 1; public $n = 5; }
function e2($m) { foreach ($m as &$x) { if (is_object($x) || is_array($x)) { foreach ($x as &$y) { if (is_int($y)) $y = -$y; } unset($y); } } unset($x); return $m; }
foreach (['A', 'B', 'C'] as $c) { try { echo json_encode(e2([[2], new $c])), "\n"; } catch (Throwable $e) { echo $c, $e->getMessage(), "\n"; } }
