<?php
class A { public int $i = 1; public ?string $s = null; }
function t(callable $f) { try { $f(); } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
$a = new A;
$l = [0, 1, 2]; $l[1] = &$a->i;
try { $l[1] = 'no'; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
$l[1] = '7'; echo json_encode($l), $a->i, "\n";
$m = $l; try { $m[1] = [1]; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
$m[1] = 8; $m[0] = 'z'; echo json_encode([$l, $m]), $a->i, "\n";
t(function () use (&$l) { $l[1] = 'bad'; }); echo json_encode($l), "\n";
t(function () use (&$l) { $l[1] = 9; $l[] = 4; }); echo json_encode([$l, $m]), "\n";
$k = $argc > 0 ? 'x' : 1;
$h = [$k => 5]; $h['r'] = &$a->i; $g = $h;
foreach ([['a'], '12', new A, null, true] as $v) { try { $g['r'] = $v; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } echo json_encode([$h, $g]), "\n"; }
$b = new A; $h['r'] = &$b->i; $h['r'] = 77; echo json_encode([$h, $g, $a->i, $b->i]), "\n";
$n = ['q' => ['w' => 1]]; $n['q']['w'] = &$b->s; $n2 = $n;
try { $n2['q']['w'] = []; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
$n2['q']['w'] = 12; var_dump($b->s, $n);
