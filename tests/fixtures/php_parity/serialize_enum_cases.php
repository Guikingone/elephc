<?php
enum PT { case A; case B; }
enum BK: string { case X = 'x'; }
class H { public $v; public ?PT $t = null; public array $l = []; private mixed $m = null; function set($m) { $this->m = $m; } }
class SS { public $d; function __serialize(): array { return ['d' => $this->d]; } }
echo serialize(PT::A), "\n", serialize([PT::A, PT::B, PT::A, 'k' => BK::X]), "\n";
$h = new H; $h->v = PT::B; $h->t = PT::A; $h->l = ['a' => PT::A, 1 => BK::X]; $h->set(BK::X);
echo serialize($h), "\n";
$s = new SS; $s->d = [$h, PT::A, ['q' => PT::B]]; echo serialize($s), "\n";
$m = $argc > 0 ? PT::A : 4; echo serialize($m), serialize(['z' => $m]), "\n";
$u = unserialize(serialize($s)); var_dump($u->d[1] === PT::A, $u->d[2]['q'] === PT::B, $u->d[0]->t === PT::A);
$o = new SplObjectStorage; $o[$h] = PT::A; echo serialize($o), "\n"; $a = new ArrayObject([PT::A]); echo serialize($a), "\n";
