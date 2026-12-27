<?php
// `+`, `-`, `*`, `/`, `%`, `**`, `|`, `++` and `--` over arrays, objects, closures and resources
// raise a TypeError naming the operand's type, whatever holds it.
class Box
{
    public $slot;
    public static $shared;
}

enum Suit
{
    case Hearts;
}

function attempt(string $label, callable $step): void
{
    try {
        $step();
        echo $label, ": ok\n";
    } catch (TypeError $e) {
        echo $label, ': ', $e->getMessage(), ' @', $e->getLine(), "\n";
    }
}

$values = [
    'object' => $argc ? new Box() : 1,
    'internal' => $argc ? new ArrayObject() : 1,
    'array' => $argc ? [1] : 1,
    'closure' => $argc ? function () {} : 1,
    'enum' => $argc ? Suit::Hearts : 1,
    'anonymous' => $argc ? new class {} : 1,
    'resource' => $argc ? STDIN : 1,
];

foreach ($values as $kind => $value) {
    echo "== $kind ", gettype($value), "\n";
    attempt('add', fn() => $value + 1);
    attempt('sub', fn() => 1 - $value);
    attempt('mul', fn() => $value * 2.5);
    attempt('div', fn() => 4 / $value);
    attempt('mod', fn() => $value % 2);
    attempt('pow', fn() => $value ** 2);
    attempt('or', fn() => $value | 1);
    attempt('text', fn() => @("5 apples" + $value));
    $box = new Box();
    $box->slot = $value;
    Box::$shared = $value;
    $list = ['k' => $value];
    $local = $value;
    try {
        $local++;
    } catch (TypeError $e) {
        echo $e->getMessage(), "\n";
    }
    try {
        $box->slot--;
    } catch (TypeError $e) {
        echo $e->getMessage(), "\n";
    }
    try {
        ++Box::$shared;
    } catch (TypeError $e) {
        echo $e->getMessage(), "\n";
    }
    try {
        $list['k']--;
    } catch (TypeError $e) {
        echo $e->getMessage(), "\n";
    }
    echo gettype($local), ' ', gettype($box->slot), ' ', gettype(Box::$shared), ' ', gettype($list['k']), "\n";
}

$nothing = $argc ? null : 1;
$nothing++;
var_dump($nothing, ($argc ? null : 1) + 1);

// A resource beside an integer stays a resource.
$stream = $argc ? STDIN : 1;
$other = $argc > 90 ? 1 : STDIN;
$short = ($argc > 90 ? 0 : STDIN) ?: 1;
$match = match (true) {
    $argc > 90 => 1,
    default => STDIN,
};
echo gettype($stream), ' ', gettype($other), ' ', gettype($short), ' ', gettype($match), "\n";
echo gettype($argc > 90 ? STDIN : 1), "\n";
