<?php
set_error_handler(function ($n, $m, $f, $l) { echo "[$m @$l]\n"; return true; });
class D { public $l = []; } #[AllowDynamicProperties] class E { public $a; }
function bref(&$x) { $x = 7; }
function t($o, $n) { $o->$n['a']['b'] = 1; $m = $n . '2'; $o->$m['a'] = 3; $m = $n . '3'; foreach ($o->$m ?? [] as $z) {} return $o; }
function c($o, $n) { $o->$n['k'] ??= 4; $m = $n . '5'; $o->$m ??= 5; return $o; }
print_r(t(new E, 'p')); print_r(t(new stdClass, 'p')); print_r(c(new E, 'p')); print_r(c(new stdClass, 'p')); print_r(t(new D, 'l'));
function nul($o, $n) { $o->$n = null; return [$o->$n, $o->{$n . 'z'}]; } var_dump(nul(new stdClass, 'q'), nul(new E, 'q'));
function std(stdClass $o, string $n) { return $o->$n; } $s = new stdClass; $s->k = null; $s->v = 'v'; var_dump(std($s, 'k'), std($s, 'v'), std($s, 'x'));
$j = json_decode('{"a":{"b":1}}'); foreach (['a', 'c'] as $k) { var_dump($j->$k); }
