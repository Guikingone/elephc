<?php
class O { public bool $f = false; public int $i = 3; public ?int $n = null; public string $s = ''; public string $t = 'abc'; public float $d = 1.5; public $u = 5; public bool $b = true; public iterable $it = []; }
function t(callable $c) { try { $c(); echo "ok\n"; } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; } }
function obj(object $x): object { return $x; }
$o = new O;
t(function () use ($o) { $o = obj($o); $o->f[] = 1; });
t(function () use ($o) { $o = obj($o); $o->f['a'] = 1; });
t(function () use ($o) { $o = obj($o); $o->b[] = 1; });
t(function () use ($o) { $o = obj($o); $o->i[] = 1; });
t(function () use ($o) { $o = obj($o); $o->i['x'] = 1; });
t(function () use ($o) { $o = obj($o); $o->n[] = 1; });
t(function () use ($o) { $o = obj($o); $o->n['k'] = 1; });
t(function () use ($o) { $o = obj($o); $o->s[] = 'x'; });
t(function () use ($o) { $o = obj($o); $o->d[] = 1; });
t(function () use ($o) { $o = obj($o); $o->u[] = 1; });
t(function () use ($o) { $o = obj($o); $o->it[] = 1; });
t(function () use ($o) { $o = obj($o); $o->i[0][1] = 1; });
var_dump($o);
