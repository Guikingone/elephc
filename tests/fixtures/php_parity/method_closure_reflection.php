<?php
class S { function on() {} static function st() {} function __invoke() {} }
class W { public $l; public $opt; function __construct(callable|array $listener) { $this->l = $listener; $this->opt = $listener instanceof \Closure ? $listener : (is_callable($listener) ? $listener(...) : null);
  if (is_array($listener)) { echo "arr\n"; } elseif ($listener instanceof \Closure) { $r = new \ReflectionFunction($listener); if ($r->isAnonymous()) echo "anon\n"; elseif ($class = $r->getClosureCalledClass()) echo $class->name, '::', $r->name, "\n"; else echo $r->name, "\n"; } else echo get_debug_type($listener), "\n"; } }
$s = new S;
foreach ([$s->on(...), S::st(...), $s(...), Closure::fromCallable([$s, 'on']), Closure::fromCallable($s), function () {}, strlen(...), [$s, 'on'], $s] as $c) new W($c);
$l = [$s, 'on']; new W($l(...)); $m = 'on'; new W($s->$m(...)); new W([$s, 'st'](...)); $f = fn() => $s->on(...); new W($f());
new W((new W([$s, 'on']))->opt); new W((new W($s))->opt); new W(Closure::fromCallable($l(...))); new W($l(...)->bindTo(new S));
$r = new ReflectionFunction($s->on(...)); $t = $r->getClosureThis(); var_dump($t); var_dump($t === $s, $t == $s); 
