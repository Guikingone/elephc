<?php
// `$o->x = &$v; $o->y = &$v;` keeps the variable and both properties on one reference.
class Slots { public $x; public $y; public mixed $m; public $d = 1; public int $i = 4; public int $j = 5; }
function dynamic() { $o = new stdClass; $v = 7; $o->x = &$v; $o->y = &$v; $o->x = 9; echo $o->y, $v, "\n"; $v = 3; echo $o->x, $o->y, "\n"; var_dump($o); $c = clone $o; $c->x = 4; echo $v, "\n"; }
function declared() { $o = new Slots; $v = 1; $o->x = &$v; $o->y = &$v; $o->m = &$v; $v = 'two'; echo $o->x, $o->y, $o->m, "\n"; $o->m = 3.5; echo $o->x, $o->y, $v, "\n"; }
function defaulted() { $o = new Slots; $v = 1; $o->d = &$v; $o->x = &$v; $o->d = 8; echo $v, $o->x, "\n"; }
function typed() { $o = new Slots; $v = 1; $o->i = &$v; $o->j = &$v; $o->i = 6; echo $v, $o->j, "\n"; }
function two() { $a = new stdClass; $b = new Slots; $v = 1; $a->p = &$v; $b->x = &$v; $a->p = 5; echo $b->x, $v, "\n"; unset($v); $b->x = 6; echo $a->p, "\n"; }
function lists() { $o = new Slots; $v = [1]; $o->x = &$v; $o->y = &$v; $o->x[] = 2; $v[] = 3; echo count($o->y), count($v), "\n"; }
dynamic(); declared(); defaulted(); typed(); two(); lists();
$o = new stdClass; $v = 7; $o->x = &$v; $o->y = &$v; $o->x = 9; echo $o->y, $v, "\n";
function same($a, $k, $l) { return ReflectionReference::fromArrayElement($a, $k)->getId() === ReflectionReference::fromArrayElement($a, $l)->getId() ? 'same' : 'different'; }
$c = (array) $o; echo same($c, 'x', 'y'), "\n"; $c['x'] = 'w'; echo $o->y, $v, "\n";
