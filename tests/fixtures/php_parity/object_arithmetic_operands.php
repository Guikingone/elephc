<?php
class F { public $v = 1; }
function trap($f) { try { return json_encode($f()); } catch (Throwable $e) { return get_class($e) . ': ' . $e->getMessage(); } }
$o = new F; $n = $argc;
echo trap(fn() => $o + 1), "\n", trap(fn() => 1 - $o), "\n", trap(fn() => $o * 2.5), "\n", trap(fn() => $o / $n), "\n", trap(fn() => $o % 2), "\n", trap(fn() => $o + $o), "\n", trap(fn() => 'a' + $o), "\n", trap(fn() => $o - [1]), "\n", trap(fn() => null + $o), "\n", trap(fn() => $o ** 2), "\n", trap(fn() => -$o), "\n", trap(fn() => $o | 1), "\n", trap(fn() => $o << 1), "\n", trap(fn() => $o & $o), "\n";
function neg(mixed $m) { return -$m; } var_dump(neg(0.0), neg("3"), neg(PHP_INT_MIN), neg(null), neg(true), neg(-2.5)); echo trap(fn() => neg($o)), "
", trap(fn() => neg([1])), "
";
