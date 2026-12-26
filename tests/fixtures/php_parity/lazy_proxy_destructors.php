<?php
set_error_handler(function ($n, $m, $f, $l) { echo $m, " on line $l\n"; return true; });
class A { public int $id = 1; public ?A $o = null; private array $l = []; public ?string $n = "x";
 function __destruct() { echo "destruct {$this->id}\n"; } function push(int $x): int { $this->l[] = $x; return 2; } }
function mk(int $i) { return (new ReflectionClass('A'))->newLazyProxy(function ($p) use ($i) { $a = new A; $a->id = $i; return $a; }); }
echo "a\n"; $p = mk(10); $p->id; unset($p);
echo "b\n"; $p = mk(11); $p->push(4); unset($p);
echo "c\n"; $p = mk(12); $c = clone $p; $c->id = 77; unset($c); unset($p);
echo "d\n"; $p = mk(13); $p->o = $p; echo $p->o->o->id, "\n"; $p->o = null; unset($p);
echo "e\n"; $p = mk(14); unset($p->n); $p->id = 3; unset($p);
echo "f\n"; $p = mk(15); var_dump((array)$p); print_r($p); unset($p);
echo "g\n"; $p = mk(16); json_encode($p); serialize($p); var_export($p); foreach ($p as $k => $v); get_object_vars($p); unset($p, $v);
echo "h\n"; $p = mk(17); isset($p->id); $x = $p == $p; unset($p);
echo "i\n"; $p = mk(18); try { echo $p->zz; } catch (Error $e) {} unset($p); echo "end\n";
