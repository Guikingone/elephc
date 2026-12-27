<?php
function appended(int $c) { $o = new stdClass; $n = 'x' . $c; $o->$n[] = 1; $o->{$n}[] = 2; print_r($o); }
function destructured(int $c) {
    $o = new stdClass; $n = 'x' . $c;
    ['a' => $o->{$n . 'b'}, 'b' => $o->z] = ['a' => 1, 'b' => 2];
    foreach ([[1, 2]] as [$o->$n, $o->{'y'}]) {}
    $r = ([$o->$n] = [9]);
    print_r($r); print_r($o);
}
class Lists {
    public $list = [1, 2]; public ?array $m = null; private $p = [];
    function add($n, $v) { $this->$n[] = $v; $this->{$n . ''}[] = $v; return $this; }
}
class Computed {
    public ArrayObject $a; public ?Computed $t = null; public array $l = [];
    function n() { echo "n"; return 'a'; }
    function v() { echo "v"; return 3; }
}
appended($argc); destructured($argc);
$o = new Lists; foreach (['list', 'm', 'p'] as $n) { $o->add($n, 'x'); } print_r($o); echo $o->list[0] + 1, "\n";
$o = new Computed; $o->a = new ArrayObject; $o->t = $o; $o->t->{$o->n()}[] = $o->v(); echo count($o->a), "\n";
$o = new Computed; $n = $argc ? 'l' : ''; [$o->$n[], $o->{$n}['k'], [$o->$n]] = [1, 2, [[5]]];
foreach ([7, 8] as $k => $o->$n[]) {}
print_r($o->l);
