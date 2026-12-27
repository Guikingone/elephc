<?php
namespace N;
function w(\Throwable $e) { echo get_class($e), ' ', str_replace(__FILE__, 'F', $e->getMessage()), ' ', $e->getLine(), "\n"; foreach ($e->getTrace() as $t) echo '   ', str_replace(__FILE__, 'F', $t['file'] ?? '-'), ':', $t['line'] ?? '-', ' ', $t['class'] ?? '', $t['type'] ?? '', str_replace(__FILE__, 'F', $t['function']), ' ', count($t['args'] ?? []), "\n"; }
class R {
 function a($v) { $f = function (int $z) { return $z; }; return $f($v); }
 function b($v) { $f = static function (int $z) { return $z; }; return $f($v); }
 function c($v) { return array_map(fn(int $z) => $z, [$v]); }
 function d($v) { return $this->run(fn(\DateTime $z) => $z, $v); }
 static function e($v) { return (function (array $z) { return $z; })($v); }
 function f($v) { return $this->run(static fn(?int $z, int ...$r) => $z, 1, $v); }
 function run(callable $c, ...$v) { return $c(...$v); }
 function g($v) { return \call_user_func(fn(int $z) => $z, $v); }
}
function h($v) { $f = fn(int $z) => $z; return $f($v); }
function i($v) { return (new R)->run(fn(int $z) => $z, $v); }
$k = $argc > 9 ? 3 : 'zz';
foreach (['a','b','d','e','f'] as $m) try { (new R)->$m($k); echo "none\n"; } catch (\TypeError $e) { w($e); }
try { (new R)->g($k); } catch (\TypeError $e) { w($e); }
try { h($k); } catch (\TypeError $e) { w($e); }
try { i($k); } catch (\TypeError $e) { w($e); }
$q = fn(int $z) => $z; try { $q($k); } catch (\TypeError $e) { w($e); }
try { (new R)->run($q, $k); } catch (\TypeError $e) { w($e); }
