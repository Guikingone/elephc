<?php
set_error_handler(function ($n, $m, $f, $l) { echo "[$m @$l]\n"; return true; });
class D { public $a = 1; public $l = []; } #[AllowDynamicProperties] class E { public $a; } class M { public $a; function __get($n) { return "m$n"; } }
function r($o, $n) { return $o->$n; } function rs(D $o, string $n) { return $o->$n; }
function sets($o, $n) { $o->$n = 1; $o->$n .= 'x'; unset($o->$n); $o->$n['k'] = 2; return $o; }
foreach ([new D, new E, new stdClass, new M] as $o) { foreach (['a', 'zz'] as $n) { var_dump(r($o, $n), isset($o->$n), empty($o->$n), $o->$n ?? 'd', $o?->$n, @$o->$n); } }
var_dump(rs(new D, 'zz')); $n = 'zz'; $d = new D; var_dump($d->$n, isset($d->$n), $d->$n ?? 'd', isset($d->$n->x), $d->$n?->x);
print_r(sets(new E, 'p')); print_r(sets(new stdClass, 'p'));
$e = new E; $n = 'i'; $e->$n++; var_dump($e->$n); $e->j = 1; $n = 'j'; $e->$n += 2; var_dump($e->$n); $n = 'w';  foreach ($e->nope ?? [] as $x);
