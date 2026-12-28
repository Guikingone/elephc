<?php
class L {
    public function __invoke(
        string $a,
        #[Opt('x')] ?string $email = null,
        #[Opt('y')] int $max = 50,
    ): int {
        return $max;
    }
    public static function st(int $x) { return $x; }
}
function f(
    int $n
) { return $n; }
function show(callable $c) {
    try { $c(); } catch (TypeError $e) { echo str_replace(__FILE__, 'FILE', $e->getMessage()), ' @', $e->getLine(), "\n"; }
}
class K { public $code; private ReflectionFunction $r;
  function __construct(callable $c) { $this->code = $c; $this->r = new ReflectionFunction($c instanceof Closure ? $c : $c(...)); }
  function args() { return ['a', null, 'abc']; }
  function run() { return $this->r->invoke(...$this->args()); }
  function runArgs() { return $this->r->invokeArgs($this->args()); } }
$l = new L;
$k = new K($l);
show(fn() => $k->run());
show(fn() => $k->runArgs());
show(fn() => (new ReflectionMethod($l, '__invoke'))->invoke($l, 'a', null, 'abc'));
show(fn() => (new ReflectionMethod($l, '__invoke'))->invokeArgs($l, ['a', null, 'abc']));
show(fn() => (new ReflectionFunction('f'))->invoke('abc'));
show(fn() => call_user_func($l, 'a', null, 'abc'));
show(fn() => call_user_func_array($l, ['a', null, 'abc']));
show(fn() => call_user_func('f', 'abc'));
show(fn() => call_user_func_array([$l, 'st'], ['abc']));
show(fn() => array_map('f', ['abc']));
show(fn() => $l('a', null, 'abc'));
show(fn() => ($k->code)(...$k->args()));
show(fn() => f('abc'));

class M {
    public function __construct(
        private string $name,
        private int $size = 1,
    ) {}
    public function take(
        int $first,
        int ...$rest
    ) { return $first; }
    public static function make(
        self $from,
        ?array $options = null,
    ) { return 1; }
}
$m = new M('m');
$text = $argc > 0 ? 'text' : 1;
show(fn() => new M('a', 'b'));
show(fn() => new M('a', $text));
show(fn() => $m->take('no'));
show(fn() => $m->take($text));
show(fn() => $m->take(1, 2, 'no'));
show(fn() => $m->take(1, 2, $text));
show(fn() => $m->take(...[1, 2, $text]));
show(fn() => M::make($m, 'no'));
show(fn() => M::make(new L));
show(fn() => (new ReflectionMethod('M', 'take'))->invoke($m, 1, 2, $text));
show(fn() => (new ReflectionMethod('M', 'make'))->invoke(null, $m, $text));
show(fn() => call_user_func([$m, 'take'], 1, 2, $text));
show(fn() => call_user_func(['M', 'make'], $m, $text));
$c = function (
    int $one,
    string $two
) { return 1; };
show(fn() => $c(1, []));
show(fn() => $c($text, 'a'));
show(fn() => (new ReflectionFunction($c))->invoke(1, [$text]));
show(fn() => array_map($c, [1], [[]]));
show(fn() => iterator_to_array(new CallbackFilterIterator(new ArrayIterator([$text]), f(...))));
$list = ['x', 'y'];
show(fn() => usort($GLOBALS['list'], $c));
