<?php
interface I {}
class B implements I { public $v = 1; }
class A extends B {
  public array $l = []; public ?A $o = null; public ?int $ni = 1; public ?string $ns = 's'; public ?array $na = null;
  public I $i; public int|string $u = 1; public self $s; public object $ob; public iterable $it = []; public ?Closure $cl = null; public int $id = 1; public string $st = 'q'; public float $f = 1.5; public bool $b = true;
  function __construct() { $this->i = new B; $this->s = $this; $this->ob = $this; }
}
class T { function __toString() { return 'T!'; } }
function show($v) { return is_object($v) ? get_class($v) : var_export($v, true); }
function vals() { return [3, '7', 'abc', 2.0, true, null, [1], new B, new A, new T, function () {}]; }
$a = new A;
foreach (['l','o','ni','ns','na','i','u','s','ob','it','cl','id','st','f','b'] as $k) {
  foreach (vals() as $n => $v) {
    $a = new A;
    $r = &$a->$k;
    try { $r = $v; echo "$k/$n ok ", str_replace("\n", '', show($a->$k)), "\n"; } catch (TypeError $e) { echo "$k/$n ", $e->getMessage(), ' ', str_replace("\n", '', show($a->$k)), "\n"; }
    unset($r);
  }
}
