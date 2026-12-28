<?php
class K { static $b = ['x' => 1]; static array $t = ['x' => 1];
static function g(string $m) { self::$$m['s'] = 1; self::${$m}['s2'] = 1; self::$$m['n'][] = 3; echo json_encode(self::$$m), "\n"; } }
function f(string $m, $t) {
echo K::$$m['x'], "\n"; echo isset(K::$$m['x']) ? 'y' : 'n', isset(K::$$m['q']) ? 'y' : 'n', "\n";
K::$$m['y'] = 2; echo json_encode(K::$b), "\n"; K::${$m}['y2'] = 2; echo json_encode(K::$b), "\n"; K::$$m[] = 5; K::$$m['z']['w'] = 6; echo json_encode(K::$b), "\n";
unset(K::$$m['x']); echo json_encode(K::$b), "\n"; K::${$t}['k'] = 9; echo json_encode(K::$t), "\n";
}
f('b', 't'); K::g('b'); K::g('t');
$n = 'b'; K::$$n['top'] = 2; echo json_encode(K::$b), "\n"; echo isset(K::$$n['top']) ? 'y' : 'n';
