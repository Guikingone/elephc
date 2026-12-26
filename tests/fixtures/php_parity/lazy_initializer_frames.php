<?php
class U { public int $id = 0; public ?string $name = null;
  public function getName(): ?string { return $this->name; } }
function show(string $t, array $bt): void {
  $o = [];
  foreach ($bt as $f) { $o[] = ($f['class'] ?? '') . '|' . ($f['type'] ?? '') . '|' . $f['function'] . '@' . ($f['line'] ?? '-'); }
  echo $t, ': ', implode(' < ', $o), "\n";
}
class P {
  private ReflectionClass $r;
  public function __construct() { $this->r = new ReflectionClass(U::class); }
  public function make(string $t): U {
    $g = $this->r->newLazyGhost(function (U $u) use ($t): void {
      show($t, debug_backtrace(DEBUG_BACKTRACE_IGNORE_ARGS)); $u->name = 'n'; });
    $this->r->getProperty('id')->setRawValueWithoutLazyInitialization($g, 4);
    return $g;
  }
  public function init(U $u): U { return $this->r->initializeLazyObject($u); }
  public function read(U $u): ?string { return $u->name; }
  public static function viaIsset(U $u): bool { return isset($u->name); }
}
$p = new P();
$p->init($p->make('explicit'));
echo $p->read($p->make('read')), "\n";
echo $p->make('getter')->getName(), "\n";
var_dump(P::viaIsset($p->make('isset')));
$u = $p->make('write'); $u->name = 'z';
$u = $p->make('foreach'); foreach ($u as $k => $v) { echo $k; } echo "\n";
$u = $p->make('clone'); $c = clone $u;
