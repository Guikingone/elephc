<?php
class Base {
    private $p = 'a';
    private int $n = 1;
    private $list = [];
    public function bump(): void { $r = &$this->p; $r .= '!'; $r = [$r]; }
    public function count(): void { $r = &$this->n; $r = '7'; $all[] = &$this->p; $all[0] = 'elem'; }
    public function other(Child $c): void { $r = &$c->p; $r = 2.5; $q = &$c->list; $q[] = 4; }
    public function named(string $k): void { $r = &$this->$k; $r = 9; }
    public function values(): string { return json_encode([$this->p, $this->n, $this->list]); }
}
class Child extends Base {
    private $p = 'b';
    private string $n = 'x';
    private $list = 'l';
    public function own(): string { return json_encode([$this->p, $this->n, $this->list]); }
    public function touch(): void { $r = &$this->p; $r = null; }
}
$c = new Child;
$c->bump(); echo $c->values(), $c->own(), "\n";
$c->count(); echo $c->values(), $c->own(), "\n";
$c->other($c); echo $c->values(), $c->own(), "\n";
$c->named('n'); $c->touch(); echo $c->values(), $c->own(), "\n";
$b = new Base; $b->bump(); $b->other($c); echo $b->values(), $c->values(), $c->own(), "\n";
$k = $argc > 5 ? Base::class : Child::class; $d = new $k; $d->bump(); echo $d->values(), $d->own(), "\n";
