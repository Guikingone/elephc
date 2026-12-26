<?php
set_error_handler(function ($no, $message, $file, $line) { echo "[$no] $message @$line\n"; return true; });
class A { private $p = 1; public $u = 2; public ?int $t = 3; function __unset($n) { echo "un $n\n"; unset($this->$n); } function has() { var_dump(isset($this->p), isset($this->u), isset($this->t)); } }
class B extends A { public $extra = 1; }
#[AllowDynamicProperties] class D { function __unset($n) { echo "D $n\n"; } }
class P { public $q = 1; }
function f($o, string $n) { unset($o->$n); }
function g(object $o, string $n) { unset($o->$n); }
function h(A $o, string $n) { unset($o->$n); }
foreach (['p', 'u', 't', 'zz'] as $n) { $a = new A; unset($a->$n); $a->has(); $a = new B; f($a, $n); $a->has(); $a = new B; g($a, $n); $a = new B; h($a, $n); }
$b = new B; $n = 'extra'; h($b, $n); var_dump(isset($b->extra));
$d = new D; $d->x = 1; $n = 'x'; unset($d->$n); var_dump(isset($d->x)); unset($d->$n); f($d, 'x'); $p = new P; f($p, 'q'); f($p, 'nope'); var_dump($p);
class Named { function __get($n) { echo "get $n\n"; return 1; } function __isset($n) { echo "is $n\n"; return true; } function __unset($n) { echo "un $n\n"; } }
function id(mixed $x): mixed { return $x; }
$a = new Named; echo $a->q, "\n"; $a->__get(id('z')); var_dump(isset($a->q)); $a->__isset(id('z')); unset($a->q); $a->__unset(id('z'));
$k = $argc ? 'dyn' : 'x'; echo $a->$k; var_dump(isset($a->$k)); unset($a->$k);
$m = id($a); echo $m->mm; var_dump(isset($m->mm)); unset($m->mm); echo $m->$k; var_dump(isset($m->$k)); unset($m->$k);
class Two { public int $a = 7; public float $f = 1.5; }
class D1 { public int $a = 7; }
class D0 { }
class DS { public string $s = 'str'; }
function r($o, $n) { return $o->$n; }
$n = $argc ? 'zz' : 'a'; $d = new Two; $d1 = new D1; $d0 = new D0; $ds = new DS;
var_dump(@$d->$n); var_dump(@$d1->$n); var_dump(@$d0->$n); var_dump(@$ds->$n); var_dump(@$d1->{$argc ? 'a' : 'b'});
