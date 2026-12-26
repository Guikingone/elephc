<?php
ob_start();
class A { public int $id = 1; protected ?string $n = 'a'; private array $l = [1]; public ?A $o = null;
  function __construct(int $id = 5) { echo "ctor\n"; $this->id = $id; }
  function getN(): ?string { return $this->n; } function setN(string $n): static { $this->n = $n; return $this; } function push(int $x): int { $this->l[] = $x; return count($this->l); }
  function me(): object { return $this; }
  function __destruct() { echo "destruct {$this->id}\n"; } }
class B extends A {}
class D extends A { public $extra; }
function mk(?object &$real = null, string $c = 'A', int $opt = 0) { return (new ReflectionClass($c))->newLazyProxy(function ($p) use (&$real) { echo "factory ", get_class($p), "\n"; return $real = new A(9); }, $opt); }
$rc = new ReflectionClass('A');
$p = mk($real); var_dump($rc->isUninitializedLazyObject($p)); var_dump($p); print_r($p); var_dump((array)$p);
echo spl_object_id($p) === spl_object_id($p->me()) ? "same\n" : "diff\n";
var_dump($rc->isUninitializedLazyObject($p));
echo $p->getN(), "\n"; var_dump($rc->isUninitializedLazyObject($p), $real === $p, $real == $p);
$p->id = 12; echo $real->id, "\n"; $real->setN('zz'); echo $p->getN(), $p->push(3), $real->push(4), "\n"; 
var_dump($p); print_r($p); var_dump((array)$p); echo json_encode($p), serialize($p), "\n"; var_export($p); echo "\n"; foreach ($p as $k => $v) echo $k, ' '; echo count(get_object_vars($p)), "\n";
$c = clone $p; $c->id = 77; echo $p->id, $c->id, get_class($c), "\n"; 
var_dump(isset($p->id), isset($p->o)); $p->o = $p; echo $p->o->o->id, "\n"; $p->o = null; unset($p->id); $p->id = 3;
unset($c); echo "--\n"; unset($p); echo "--\n"; $real = null; echo "--\n";
$q = mk($r2, 'B'); echo get_class($q), $q->id, get_class($r2), "\n"; $q = null; $r2 = null;
$q = mk($r2, 'D'); try { $q->id; } catch (Throwable $e) { echo get_class($e), $e->getMessage(), "\n"; } $q = null; $r2 = null;
foreach ([fn($p) => $p, fn() => null, fn() => new stdClass, fn() => throw new Exception('no'), fn() => mk()] as $f) { $q = $rc->newLazyProxy($f); try { echo $q->id; } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; } var_dump($rc->isUninitializedLazyObject($q)); }
$q = mk($r2); var_dump($rc->initializeLazyObject($q) === $r2, $rc->initializeLazyObject($q) === $r2); $q = null; $r2 = null;
$q = mk($r2); var_dump($rc->markLazyObjectAsInitialized($q) === $q, $q->id); $q = null;
$q = mk($r2); $rc->getProperty('id')->setRawValueWithoutLazyInitialization($q, 4); echo $q->id, "\n"; var_dump($rc->isUninitializedLazyObject($q)); echo $q->getN(), $q->id, "\n"; $q = null; $r2 = null;
$w = new A(2); $rc->resetAsLazyProxy($w, fn() => new A(6)); echo "reset\n"; echo $w->id, "\n"; try { $rc->resetAsLazyProxy($w, fn() => new A(7)); echo $w->id, "\n"; } catch (Throwable $e) { echo $e->getMessage(), "\n"; }
$rf = &$w->id; $rf = 40; echo $w->id, "\n"; $n = 'id'; echo $w->$n, "\n"; $w->$n++; $w->id += 2; echo $w->id, "\n"; echo $rc->getProperty('n')->getValue($w), "\n"; $rc->getProperty('id')->setValue($w, 8); echo $w->id, "\n"; echo "end\n";
foreach (explode('#', ob_get_clean()) as $i => $part) echo $i ? '#' : '', ltrim($part, '0123456789');
