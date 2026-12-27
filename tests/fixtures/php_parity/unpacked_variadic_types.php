<?php
interface Shape {}
class Dot implements Shape { public function __toString(): string { return 'dot'; } }
function show(callable $call): void {
    try { echo json_encode($call()), "\n"; }
    catch (TypeError $e) { echo explode(', called', $e->getMessage())[0], "\n"; }
}
function ints(int ...$v) { return $v; }
function floats(string $first, float ...$v) { return [$first, $v]; }
function strings(string ...$v) { return $v; }
function bools(bool ...$v) { return $v; }
function maybe(?int ...$v) { return $v; }
function either(int|string ...$v) { return $v; }
function lists(array ...$v) { return $v; }
function shapes(Shape ...$v) { return count($v); }
function maybeShapes(?Shape ...$v) { return count($v); }
function walk(iterable ...$v) { return count($v); }
function plain(...$v) { return $v; }
class Calls {
    public function m(int $a, int ...$v) { return [$a, $v]; }
    public static function s(string ...$v) { return $v; }
}
function source(array $values): Generator { yield from $values; }

$x = 5;
$linked = [2 => 30, 0 => 10, 1 => 20];
$linked[0] = &$x;
show(fn() => ints(...$linked));
$x = '7';
show(fn() => ints(...$linked));
$x = 'abc';
show(fn() => ints(...$linked));
$copy = plain(...$linked);
$x = 'changed';
echo json_encode($copy), "\n";

show(fn() => ints(...[1, '2', 3.0, true]));
$mixed = json_decode('{"a":"4","b":2}', true);
show(fn() => ints(...$mixed));
show(fn() => ints(1, ...$mixed));
$mixed = json_decode('[1,"x"]', true);
show(fn() => ints(...$mixed));
show(fn() => (new Calls)->m(...$mixed));
show(fn() => Calls::s(...$mixed));
$mixed = json_decode('["q",1,"2.5"]', true);
show(fn() => floats(...$mixed));
show(fn() => floats('r', ...json_decode('{"k":[]}', true)));
show(fn() => strings(...[new Dot, 1, 2.5, false]));
show(fn() => bools(...json_decode('[1,"a",0,null]', true)));
show(fn() => maybe(...json_decode('[1,"2",null]', true)));
show(fn() => maybe(...json_decode('[1,null,"z"]', true)));
show(fn() => either(...json_decode('[1,"b",null]', true)));
show(fn() => lists(...json_decode('[[1],2]', true)));
show(fn() => shapes(...[new Dot, new Dot]));
show(fn() => shapes(...json_decode('{"a":2}', true)));
show(fn() => maybeShapes(...[null, new Dot]));
show(fn() => maybeShapes(...json_decode('[null,2]', true)));
show(fn() => walk(...json_decode('[[1],"n"]', true)));
show(fn() => ints(...source([1, '2'])));
show(fn() => ints(...source([1, 'z'])));
$list = [1, null];
show(fn() => maybe(...$list, ...['3']));
show(fn() => maybe(1, null, '3'));
