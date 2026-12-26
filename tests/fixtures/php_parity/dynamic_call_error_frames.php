<?php
class Post { private ?DateTimeImmutable $p = null;
 public function setP(DateTimeImmutable $p): void
 {
   $this->p = $p;
 }
 function rI($x): int { return $x; }
 function me(int $x = 1): string { return implode(' < ', array_column(debug_backtrace(DEBUG_BACKTRACE_IGNORE_ARGS), 'function')); }
}
function fn1(DateTimeImmutable $p) {}
function attempt(string $label, Closure $f): void {
  try { $f(); echo $label, " none\n"; }
  catch (TypeError $e) {
    echo $label, ' ', (basename($e->getFile()) === basename(__FILE__) ? 'here' : 'other'), ':', $e->getLine();
    foreach ($e->getTrace() as $f) { echo ' < ', $f['class'] ?? '', $f['type'] ?? '', str_starts_with($f['function'], '{') ? '{closure}' : $f['function'], ':', $f['line'] ?? '-'; }
    echo "\n";
  }
}
$p = new Post; $n = $argc ? null : new DateTimeImmutable; $arr = $argc ? [] : 1;
$m = $argc ? 'setP' : 'rI'; $ff = $argc ? 'fn1' : 'strlen';
attempt('direct', fn() => $p->setP($n));
attempt('dynamic name', fn() => $p->$m($n));
attempt('call_user_func', fn() => call_user_func([$p, 'setP'], $n));
attempt('call_user_func_array', fn() => call_user_func_array([$p, $m], [$n]));
attempt('reflection', fn() => (new ReflectionMethod($p, 'setP'))->invoke($p, $n));
attempt('dynamic function', fn() => $ff($n));
attempt('return', fn() => $p->rI($arr));
echo (new ReflectionMethod($p, 'me'))->invoke($p, 3), "\n", (new ReflectionMethod($p, 'me'))->invokeArgs($p, [3]), "\n";
