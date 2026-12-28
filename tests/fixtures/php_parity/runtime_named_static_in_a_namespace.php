<?php
namespace App;
class K { static $i = 3; static $a = [1, 2]; static $n = null; static float $f = 1.5; }
function f(string $m, $v) { K::$$m = $v; var_dump(K::$$m); }
f('i', 'str'); f('i', [1, 'z' => 2]); f('a', 'x'); f('n', 4); f('f', 2);
class L { static $a = [1, 2, 3]; }
function u(string $m) { unset(L::$$m[1]); echo \json_encode(L::$a), "\n"; }
u('a');
