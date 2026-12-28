<?php
class B { private array $l = [1]; private $m = ['a' => 1]; private ?array $n = null; private string $s = 'ab';
  function f(C $c) { $c->l[] = 2; $c->l['k'] = 3; $c->m['b'] = 2; $c->m[] = 5; unset($c->m['a']); $c->l[0] += 4; $c->l[1]++; $c->s .= 'c';
    foreach ($c->l as $k => &$v) { $v = "$k:$v"; } unset($v);
    return [$c->l, $c->m, $c->s]; }
  function g(): array { return [$this->l, isset($this->n['x']), empty($this->m['zz'])]; } }
class C extends B { private $l = "x"; public int $m = 4; protected float $n = 1.5; public array $s = []; function own() { return [$this->l, $this->m, $this->n, $this->s]; } }
class D extends C {}
foreach ([new C, new D] as $c) { echo json_encode($c->f($c)), json_encode($c->g()), json_encode($c->own()), "\n"; }
for ($i = 0; $i < 2; $i++) { }
class K { public static $a = []; public static $b = 0; }
$n = 'a'; $f = fn($v) => K::$$n[] = $v; $f(3); $f(4); for (K::$$n[] = 1, $m = 'b', K::$$m = 5; K::$$m > 0; K::$$m = K::$$m - 1) {} echo json_encode([K::$a, K::$b]), "\n";
function t($n) { try { K::${$n} = 1; } catch (Error $e) { return $e->getMessage(); } finally { echo 'F'; } return 'ok'; } echo t('zz'), t('b'), "\n";
