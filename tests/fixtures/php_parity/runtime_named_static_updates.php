<?php
error_reporting(E_ALL & ~E_DEPRECATED);
class K { static $b = ['x' => 1]; static $i = 3; static int $t = 5; static $s = 'az'; static $nul = null; static $o; }
function n(string $s) { echo "[$s]"; return $s; }
function f(string $m) {
  K::$$m += 2; echo K::$$m, "\n"; K::$$m++; ++K::$$m; echo K::$$m, "\n"; echo K::$$m++, K::$$m, --K::$$m, "\n";
  K::${n($m)} -= 1; K::${n($m)}++; echo K::${n($m)}--, "\n"; echo (K::$$m .= '9'), "\n"; }
f('i'); f('t');
$s = 's'; K::$$s++; echo K::$s, "\n"; $u = 'nul'; K::$$u ??= [1, 'k' => str_repeat('v', 3)]; K::$$u ??= 5; echo json_encode(K::$nul), "\n";
$b = 'b'; K::$$b['x'] += 4; K::$$b['x']++; K::$$b['n'] ??= str_repeat('n', 2); K::${n('b')}[n('x')] .= 'q'; echo json_encode(K::$b), "\n";
echo K::$$b['c'] = 5, json_encode(K::$$b[] = 8), "\n"; [K::$$b['l0'], K::$$b[]] = [str_repeat('l', 2), 2]; echo json_encode(K::$b), "\n";
$o = 'o'; K::$$o = new stdClass; K::$$o->v = 8; K::$$o->a['z'][] = 1; K::$$o->v += 2; echo json_encode(K::$o), "\n";
[$x, K::$$o] = [1, 2]; echo K::$o, "\n";
$x = 'none'; try { K::$$x += 1; } catch (Error $e) { echo $e->getMessage(), "\n"; }
try { K::$$x[] = 1; } catch (Error $e) { echo $e->getMessage(), "\n"; }
$t = 't'; try { K::$$t = 'abc'; } catch (Error $e) { echo $e->getMessage(), "\n"; } try { K::$$t[] = 1; } catch (Error $e) { echo $e->getMessage(), "\n"; }
