<?php
class P { public function __construct(private mixed $c, private object $o) {}
  function a($n) { return isset($this->c[$n]) ? 'y' : 'n'; } function b($n) { return isset($this->o[$n]) ? 'y' : 'n'; }
  function c(object $o, $n) { return isset($o[$n]) ? 'y' : 'n'; } function d(object $o, $n) { return empty($o[$n]) ? 'y' : 'n'; } function e(object $o, $n) { return $o[$n] ?? 'dflt'; }
  function f(object $o, $n) { $o[$n] = 4; return $o[$n]; } function g(object $o, $n) { unset($o[$n]); return count($o); } }
$o = new ArrayObject(['a' => 1]); $p = new P($o, $o);
foreach (['a', 'z'] as $n) echo $p->a($n), $p->b($n), $p->c($o, $n), $p->d($o, $n), $p->e($o, $n), "\n";
echo $p->f($o, 'q'), $p->g($o, 'q'), "\n";
