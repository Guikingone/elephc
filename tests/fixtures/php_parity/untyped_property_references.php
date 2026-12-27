<?php
class R { public $free = 1; public int $n = 1; public $s = 'a'; public $z; public $l = [1]; public $f = 1.5; public $b = false; static $st = 3; }
function f(R $p) { $z = &$p->free; $z = 'q'; echo $p->free, "\n"; $p->free = [2]; echo json_encode($z), "\n"; }
function g(R $p) { $z = &$p->n; try { $z = 'q'; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } echo $p->n, "\n"; }
function h(R $p) { $z = &$p->s; $z = 4; $p->s++; echo json_encode($z); $y = &$p->z; $y = [1]; $y[] = 2; echo json_encode($p); }
function i(R $p) { $z = &$p->f; $z = 'x'; $y = &$p->b; $y = null; var_dump($p->f, $p->b); }
function k(R $p) { $z = &$p->l; $z['a'] = 'q'; echo json_encode($p->l), "\n"; }
function early(R $p) { return $p->free + 1; }
f(new R); g(new R); h(new R); i(new R); echo early(new R), "\n"; k(new R);
class U extends R { function m() { $q = &$this->free; $q = 2.5; return $this->free; } }
echo (new U)->m(), early(new U), "\n";
