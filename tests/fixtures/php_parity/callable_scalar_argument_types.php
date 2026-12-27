<?php
declare(strict_types=1);
class V { function vu(int|string $q) { return $q; } function fs(float|string $q) { return $q; } function ff(float|array $q) { return $q; } function ib(int|null|array $q) { return $q; } function s(string|array $q) { return $q; } }
class S { function __toString() { return 'S'; } }
function show(string $l, callable $r) { try { echo $l, ' ', var_export($r(), true), "\n"; } catch (Throwable $e) { echo $l, ' ', get_class($e), ' ', str_replace(__FILE__, 'F', $e->getMessage()), ' ', $e->getLine(), "\n"; } }
function viaM(object $o, string $m, mixed $v) { return $o->$m($v); }
foreach ([null, 'zz', '12', 4.0, 4.5, [1], true, new S, 9] as $n => $v) foreach (['vu','fs','ff','ib','s'] as $m) show("m$n$m", fn() => viaM(new V, $m, $v));
