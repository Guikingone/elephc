<?php
// `Base` declares `$m` and `$l` private; `Child` redeclares both with other types. Inside `Base`
// a receiver typed `Child` still reaches the slots of `Base`.
class Base {
    private $m = ['a' => 1, 'b' => 2];
    private array $l = [1, 2];
    private ?array $n = null;
    function read(Child $c) { return [$c->m, isset($c->m['a']), $c->m['a'] ?? 'none', $c->m['z'] ?? 'none', count($c->l)]; }
    function drop(Child $c) { unset($c->m['a'], $c->l[0]); return [$c->m, $c->l]; }
    function nest(Child $c) { $c->n['x']['y'] = 1; $c->n['x'][] = 7; return $c->n; }
    function spread(Child $c) { [$c->l['p'], $c->m['q']] = [10, 11]; return [$c->l, $c->m]; }
    function bind(Child $c) {
        $r = &$c->m['z'];
        $r = 9;
        unset($r);
        foreach ($c->l as $k => &$v) {
            $v = "$k:$v";
        }
        return [$c->l, $c->m];
    }
}
class Child extends Base {
    public int $m = 4;
    public string $l = 'x';
    protected float $n = 1.5;
    function own() { return [$this->m, $this->l, $this->n]; }
}
$c = new Child;
foreach (['read', 'drop', 'nest', 'spread', 'bind', 'read'] as $method) {
    if ($method === 'read') {
        echo 'read: ', json_encode($c->read($c)), "\n";
    } else {
        echo $method, ': ', json_encode($c->$method($c)), "\n";
    }
}
echo json_encode($c->own()), "\n";

// A whole-value store of another type widens the slot of the declaring class only.
class Holder {
    private $m = ['a' => 1];
    function store(Narrow $c) { $c->m = 5; return $c->m; }
    function read(Narrow $c) { return [$c->m, $c->m['a'] ?? 'none']; }
}
class Narrow extends Holder {
    public string $m = 'own';
}
$n = new Narrow;
echo json_encode($n->read($n)), json_encode($n->store($n)), json_encode($n->read($n)), $n->m, "\n";
