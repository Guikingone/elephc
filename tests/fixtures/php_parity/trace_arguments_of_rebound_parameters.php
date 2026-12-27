<?php
set_error_handler(function ($n, $m) { throw new Exception($m); });
function fail() { throw new Exception('x'); }
function late(string $query) { fail(); $query = [1]; return $query; }
function twice(string $query) { $x = $query; $query = [1]; fail(); $query = 'k'; return $x; }
function toString(int $n) { $n = "s$n"; fail(); return $n; }
function toInt(string $n) { $n = strlen($n); fail(); return $n; }
function container(array $n) { $n[] = 1; if (count($n) > 2) $n = 'k'; fail(); $n = 'z'; return $n; }
foreach ([['late', 'abc'], ['twice', 'abc'], ['toString', 3], ['toInt', 'abc'], ['container', []], ['container', [1, 2]]] as [$f, $a]) {
    try { $f($a); } catch (Exception $e) { echo $f, ' ', json_encode($e->getTrace()[1]['args']), "\n"; }
}
