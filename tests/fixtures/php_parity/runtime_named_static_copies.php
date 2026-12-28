<?php
class K { static $b = ['x' => 1]; static array $t = ['x' => 1]; static ?array $n = null; static int $i = 3; }
function show(string $m) { echo $m, json_encode(K::$$m), "\n"; }
function f(string $m) {
  $copy = K::$$m;
  K::$$m['y'] = str_repeat('a', 3);
  K::$$m[] = str_repeat('b', 3);
  K::$$m['o'] = new ArrayObject([1]);
  K::$$m['o'][] = 4;
  K::$$m['z']['w'] = [str_repeat('c', 2)];
  K::$$m['z']['w'][] = $copy;
  echo json_encode($copy), "\n"; show($m);
  unset(K::$$m['z']['w'][0], K::$$m['none']['k'], K::$$m['x']);
  show($m);
}
f('b'); f('t'); f('n');
try { $i = 'i'; K::$$i[] = 5; } catch (Error $e) { echo get_class($e), $e->getMessage(), "\n"; }
try { $i = 'i'; K::$$i['a']['b'] = 5; } catch (Error $e) { echo get_class($e), $e->getMessage(), "\n"; }
echo K::$i, "\n";
