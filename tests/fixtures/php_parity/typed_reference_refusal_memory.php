<?php
// A value refused by the typed property behind a reference is released, and so is the array written.
class A { public int $i = 1; }
function set(&$r, $v) { $r = $v; }
function one($mode) {
  $a = new A; $box = ['z' => 1]; $box['k'] = &$a->i; $copy = $box;
  $f = function ($v) use (&$box) { try { $box['k'] = $v; } catch (TypeError $e) {} };
  if ($mode == 0) { try { $copy['k'] = 'no'; } catch (TypeError $e) {} }
  if ($mode == 1) { $f('zz'); }
  if ($mode == 2) { $f(5); $copy['k'] = 6; }
  if ($mode == 3) { try { $box['k'] = str_repeat('x', 5); } catch (TypeError $e) {} }
  if ($mode == 4) { $w = $box; $w['n'] = 1; $w['k'] = 2; $w = 5; $w = [1]; $w[0] = 'a'; }
  if ($mode == 5) { $l = [1, 2]; $l[1] = &$a->i; $c = $l; try { $c[1] = 'no'; } catch (TypeError $e) {} $c[1] = 4; }
  if ($mode == 6) { $r = &$a->i; try { $r = 'no'; } catch (TypeError $e) {} }
  if ($mode == 7) { try { set($a->i, 'zz'); } catch (TypeError $e) {} }
}
for ($m = 0; $m < 8; $m++) {
  one($m); $u = memory_get_usage();
  for ($i = 0; $i < 1000; $i++) one($m);
  echo $m, memory_get_usage() - $u < 1000 ? " kept\n" : " leaked\n";
}
