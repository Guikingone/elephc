<?php
class Out {
    private array $sections;
    private array $lines = [];
    public function __construct(array &$sections, public string $name) {
        array_unshift($sections, $this);
        $this->sections = &$sections;
    }
    public function names(): string { $r = []; foreach ($this->sections as $s) { $r[] = $s->name; } return implode(',', $r); }
    public function count(): int { return count($this->sections); }
}
class Console {
    private array $sections = [];
    public function section(string $n): Out { return new Out($this->sections, $n); }
    public function n(): int { return count($this->sections); }
}
$c = new Console; $a = $c->section('a'); echo $a->names(), ' ', $c->n(), "\n"; $b = $c->section('b'); echo $a->names(), ' ', $b->names(), ' ', $c->n(), "\n"; $d = $c->section('d'); echo $a->names(), ' ', $a->count(), "\n";
function f() { $list = []; $x = new Out($list, 'x'); $y = new Out($list, 'y'); echo $x->names(), ' ', count($list), "\n"; } f();
