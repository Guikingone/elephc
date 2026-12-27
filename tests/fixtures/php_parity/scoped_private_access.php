<?php
class B { private $p = 'b'; private int $n = 1; private array $l = [1];
 function f(C $c) { echo $c->p, $c->n; $c->p = 'B2'; $c->n += 4; echo $c->p, $c->n, json_encode($c->l), isset($c->p) ? 'y' : 'n', "\n"; unset($c->p); echo isset($c->p) ? 'y' : 'n', "\n"; }
 function g(C $c) { $c->n++; $r = &$c->l; $r[] = 5; return [$c->n, $c->l]; } }
class C extends B { private $p = 'c'; private string $n = 'cn'; private $l = 'cl'; function h() { return [$this->p, $this->n, $this->l]; } }
$c = new C; $c->f($c); echo json_encode([$c->g($c), $c->h()]), "\n";
