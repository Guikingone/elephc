<?php
class Bag { private array $attrs = []; public function __construct(private string $key) {} public function getStorageKey(): string { return $this->key; }
    public function initialize(array &$a): void { $this->attrs = &$a; } public function set(string $k, mixed $v): void { $this->attrs[$k] = $v; } public function all(): array { return $this->attrs; } }
class Storage {
    private array $bags;
    public function __construct() { $this->bags = [new Bag('one'), new Bag('two')]; }
    protected function loadSession(?array &$session = null): void {
        if (null === $session) { $session = &$_SESSION; }
        foreach ($this->bags as $bag) {
            $key = $bag->getStorageKey();
            $session[$key] = isset($session[$key]) && \is_array($session[$key]) ? $session[$key] : [];
            $bag->initialize($session[$key]);
        }
    }
    public function run(int $i): void { $_SESSION = ['two' => ['k' => 1]]; $this->loadSession(); $this->bags[0]->set('a', $i); echo json_encode($_SESSION), json_encode($this->bags[1]->all()), "\n"; }
    public function own(): void { $mine = []; $this->loadSession($mine); $this->bags[1]->set('b', 2); echo json_encode($mine), "\n"; }
}
$s = new Storage; $s->run(1); $s->run(2); $s->own(); $s->run(3);
