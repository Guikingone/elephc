<?php
ob_start();
class A { public int $id = 1; public string $n = "d"; private $z = 5; function __clone() { echo "clone#", spl_object_id($this) > 0 ? "y" : "n", " ", $this->id, "\n"; $this->id++; } function z() { return $this->z; } }
$r = new ReflectionClass('A');
$mk = function () use ($r) { return $r->newLazyProxy(function (A $p) { echo "factory\n"; $a = new A; $a->id = 7; return $a; }); };
$p = $mk(); $c = clone $p; var_dump($r->isUninitializedLazyObject($p), $c, $p); 
$c->id = 100; echo $p->id, " ", $c->id, "\n";
echo "--mark on initialized\n"; var_dump($r->markLazyObjectAsInitialized($p) === $p, $r->markLazyObjectAsInitialized($p) === $r->initializeLazyObject($p));
var_dump($r->getLazyInitializer($p), $r->getProperty('id')->isLazy($p));
echo "--props\n"; $q = $mk(); var_dump(isset($q->id)); unset($q->n); var_dump(isset($q->n)); print_r($q); var_dump((array)$q); var_dump(serialize($q)); var_export($q); echo json_encode($q), "\n";
foreach ($q as $k => $v) echo "$k=$v\n"; foreach ($q as $k => &$w) { $w = 3; } unset($w); echo $q->id, $q->z(), "\n"; 
var_dump(get_mangled_object_vars($q), get_object_vars($q));
class G { public $a = 1; private $d = ['k' => 'v']; function __get($n) { echo "get $n\n"; return $this->d[$n] ?? null; } function __set($n, $v) { echo "set $n\n"; $this->d[$n] = $v; } function __isset($n) { echo "isset $n\n"; return isset($this->d[$n]); } }
$g = (new ReflectionClass('G'))->newLazyProxy(function () { echo "gf\n"; return new G; });
echo $g->k, "\n"; $g->m = 4; echo $g->m, "\n"; var_dump(isset($g->zz));
echo "--reset\n"; $o = new A; $o->id = 50; $r->resetAsLazyProxy($o, function ($x) { echo "rf\n"; $b = new A; $b->id = 60; return $b; }); var_dump($r->isUninitializedLazyObject($o)); echo $o->id, "\n"; var_dump($o);
debug_zval_refcount: ;
$h = $mk(); $id = &$h->id; $id = 77; echo $h->id, "\n"; $h->id += 3; $h->id++; echo $id, "\n"; var_dump($h == $mk(), $h < $p);
$s = $mk(); try { $r->getProperty('id')->skipLazyInitialization($s); echo $s->id, "\n"; var_dump($s); echo $s->n, $s->id, "\n"; } catch (Error $e) { echo $e->getMessage(); }
$real = $r->initializeLazyObject($s); $r->resetAsLazyGhost($real, function ($x) { echo "ghost\n"; $x->id = 5; }); echo $s->id, "\n";
$w = $r->newLazyProxy(function ($p) { try { echo $p->id; } catch (Error $e) { echo $e->getMessage(), "\n"; } return new A; }); echo $w->id, "\n";
$ser = $r->newLazyProxy(function ($p) { echo "never\n"; return new A; }, ReflectionClass::SKIP_INITIALIZATION_ON_SERIALIZE); echo serialize($ser), "\n";
foreach (explode('#', ob_get_clean()) as $i => $part) echo $i ? '#' : '', ltrim($part, '0123456789');
