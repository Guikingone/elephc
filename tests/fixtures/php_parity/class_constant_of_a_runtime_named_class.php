<?php
// `$name::CONST` reads an enum case, an inherited or interface constant, and refuses like php.
interface HasSeven { const SEVEN = 7; }
enum Suit: string implements HasSeven { case Hearts = 'h'; case Spades = 's'; const Wild = self::Spades; }
class Base { private const HIDDEN = 1; protected const GUARDED = 2; const OPEN = ['a' => 3];
    function own($name) { return $name::HIDDEN + $name::GUARDED; } }
class Child extends Base implements HasSeven {}
class Watched { const TAG = 'watched'; function __destruct() { echo "gone\n"; } }

function read($name, int $which) {
    return match ($which) {
        0 => $name::Hearts, 1 => $name::Wild, 2 => $name::SEVEN, 3 => $name::OPEN,
        4 => $name::HIDDEN, 5 => $name::GUARDED, 6 => $name::MISSING,
    };
}
foreach (['Suit', '\\Suit', 'Base', 'Child', 'HasSeven', 'Nope'] as $name) {
    for ($which = 0; $which < 7; $which++) {
        try { echo "$name $which: "; var_dump(read($name, $which)); }
        catch (Error $e) { echo get_class($e), ' ', $e->getMessage(), "\n"; }
    }
}
echo (new Base)->own('Base'), "\n";
foreach ([new Child, 3, null, 1.5, []] as $value) {
    try { echo read($value, 2), "\n"; } catch (Error $e) { echo $e->getMessage(), "\n"; }
}
function watched() { $make = fn ($argument) => $argument ? new Watched : 'Watched'; echo $make(1)::TAG, "\n"; echo "after\n"; }
watched();
foreach (['Suit::Wild', 'suit::Hearts', 'HasSeven::SEVEN', 'HasSeven::NONE', 'Nope::NONE'] as $name) {
    try { var_dump(constant($name)); } catch (Error $e) { echo $e->getMessage(), "\n"; }
}
