<?php
set_error_handler(function ($n, $m) { echo "[$m]\n"; return true; });
class D { public $l = []; public $s = 5; }
#[AllowDynamicProperties] class E { public $a; }
function t($o, $n) { $o->$n['a']['b'] = 1; $m = $n . '2'; $o->$m['a'] = 3; return $o; }
print_r(t(new E, 'p'));
print_r(t(new D, 'l'));
function s($o, $n) { $o->$n = 'str'; $m = $n . '2'; $o->$m = 3; return $o; }
print_r(s(new E, 'p'));
print_r(s(new D, 's'));
function d($o, $n) { unset($o->$n['a']); return $o; }
print_r(d(new E, 'a'));
$d = new D; $d->l = ['a' => 1, 'b' => 2]; print_r(d($d, 'l'));
