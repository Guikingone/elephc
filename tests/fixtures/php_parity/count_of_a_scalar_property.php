<?php
class C { public int $n = 3; public string $s = 'x'; public bool $b = true; public float $f = 1.5; }
function t(callable $f) { try { echo $f(), "\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
$c = new C;
t(function () use ($c) { return count($c->n); }); t(function () use ($c) { return count($c->s); });
t(function () use ($c) { return count($c->b); }); t(function () use ($c) { return count($c->f); });
t(function () { return count(null); }); t(function () use ($c) { return count($c); });
