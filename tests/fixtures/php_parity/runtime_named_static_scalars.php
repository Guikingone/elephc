<?php
class K { static $i = 3; static int $t = 5; static $s = 'az'; static float $f = 1.5; static $o; }
function set(string $m, $v) { K::$$m = $v; var_dump(K::$$m); }
set('i', 4); set('f', 2); set('i', [str_repeat('v', 2)]); set('s', null);
function container(string $m) { K::$$m = new ArrayObject([1]); K::$$m['k'] = 9; K::$$m[] = 4; echo json_encode(K::$o), "\n"; }
container('o');
foreach (['t', 'f'] as $m) { try { K::$$m[] = 1; } catch (Error $e) { echo $e->getMessage(), "\n"; } }
var_dump(isset(K::${'nope'}), isset(K::${'t'}), K::${'nope'}['k'] ?? 'default', empty(K::${'nope'}), [K::$i, K::$t]);
