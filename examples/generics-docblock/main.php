<?php

// Generics written as PHPStan annotations: function-level and method-level `@template`.
//
// Every line of this file is valid PHP: the type parameters live in comments. Run it with
// `php main.php` and it works; compile it with elephc and each call is specialized to the
// types it is given, exactly as `function id<T>(T $v): T` does in the native syntax.
//
// Only FUNCTION and METHOD templates are read. A `@template` above a CLASS, an interface or a
// trait (and its `@extends` / `@implements`) is left alone, because php knows one class under
// its written name: `class_exists('Box')`, `new $class` and `get_class()` must keep working.
// A class that needs a real type parameter uses the native syntax (`class Box<T>`, see
// `examples/generics/`), which cannot run on php-src.

/**
 * The function surface: `@template` declares the parameter, `@param` and `@return` type the
 * signature. Only an annotation MENTIONING `T` is read as a declaration.
 *
 * @template T
 * @param array<T> $items
 * @return T
 */
function firstOf(array $items)
{
    return $items[0];
}

/**
 * A bound and a default are read too: `T of Countable`, `U = string`.
 *
 * @template T of Countable
 * @param T $items
 */
function size($items): int
{
    return count($items);
}

// A class that is NOT generic: a method can still declare its own template.
class Identity
{
    /**
     * @template T
     * @param T $value
     * @return T
     */
    public function copy($value)
    {
        return $value;
    }

    /**
     * @template T
     * @param T ...$values
     * @return T
     */
    public static function first(...$values)
    {
        return $values[0];
    }

    // No type parameter is mentioned, so this is left exactly as written.
    public function describe(string $prefix): string
    {
        return $prefix;
    }
}

// Enum methods bind their own templates while the case keeps its singleton identity.
enum IdentityCase
{
    case One;

    /**
     * @template T
     * @param T $value
     * @return T
     */
    public function copy($value) { return $value; }
}

// A constructor template gives promoted properties concrete storage at each new expression.
class Value
{
    /**
     * @template T
     * @param T $value
     */
    public function __construct(public $value) {}
}

/**
 * A container written with class-level annotations. They are left alone: php knows one class
 * under its written name, so `Box` stays an ordinary class here and holds any value.
 *
 * @template T
 */
class Box
{
    /** @var T */
    private $value;

    /** @param T $value */
    public function __construct($value)
    {
        $this->value = $value;
    }

    /** @return T */
    public function get()
    {
        return $this->value;
    }

    /** @param T $value */
    public function set($value): void
    {
        $this->value = $value;
    }

    // No type parameter is mentioned, so this is left exactly as written.
    public function describe(string $prefix): string
    {
        return $prefix;
    }
}

/**
 * A promoted constructor parameter is one declaration in the source and two in the AST — the
 * parameter and the property. Both are retyped, or the class would disagree with itself.
 *
 * @template T
 */
final class Pair
{
    /**
     * @param T $first
     * @param T $second
     */
    public function __construct(private $first, private $second) {}

    /** @return T */
    public function first()
    {
        return $this->first;
    }

    /** @return T */
    public function second()
    {
        return $this->second;
    }
}

/**
 * An interface is a template too, and `@extends` is how one names the instantiation it
 * inherits — the interface's `extends` list is where elephc records those arguments.
 *
 * @template T
 */
interface Reader
{
    /** @return T */
    public function read();
}

/**
 * `@implements Reader<T>` passes this class's own parameter through to the interface.
 *
 * @template T
 * @implements Reader<T>
 */
abstract class Holder implements Reader
{
    /** @param T $slot */
    public function __construct(protected $slot) {}

    /** @return T */
    public function read()
    {
        return $this->slot;
    }
}

/**
 * A class with no type parameters of its own still names what it inherits. Naming someone
 * else's instantiation is not the same as declaring a parameter.
 *
 * @extends Holder<int>
 * @implements Reader<int>
 */
final class IntHolder extends Holder
{
    public function doubled(): int
    {
        return $this->read() * 2;
    }
}

// A parameter default may construct a template, as it may any other class.
function unbox(Box $box = new Box('default'))
{
    return $box->get();
}

$number = new Box(41);
$number->set($number->get() + 1);
$word = new Box('hi');

echo $number->get(), '|', $word->get(), '|', $word->describe('ok'), "\n";

$ints = new Pair(3, 4);
$words = new Pair('a', 'b');

echo $ints->first() + $ints->second(), '|', $words->first() . $words->second(), "\n";

$held = new IntHolder(21);

echo $held->doubled(), '|', $held->read(), "\n";
echo firstOf([10, 20]), '|', firstOf(['x', 'y']), "\n";
$constructedNumber = new Value(7);
$constructedText = new Value('eight');
echo $constructedNumber->value + 1, '|', strtoupper($constructedText->value), "\n";
echo size([1, 2, 3]), '|', size(new ArrayObject([1, 2])), "\n";

$identity = new Identity();
echo $identity->copy(7), '|', $identity->copy('seven'), '|', $identity->describe('ok'), "\n";
echo Identity::first(3, 4), '|', Identity::first('a', 'b'), "\n";
echo IdentityCase::One->copy(8), '|', IdentityCase::One->copy('eight'), "\n";

// The class keeps its written name: php and elephc agree, and `class_exists` finds it.
echo get_class($identity), '|', var_export(class_exists('Identity'), true), "\n";
// Under php-src `Box` is one ordinary class. elephc compiles one class per instantiation
// (`Box<int>`, `Box<string>`), and each still reports the name the source wrote, so code that
// compares or indexes by class name sees what php-src shows. Native `class Box<T>` keeps its
// instantiated names.
echo unbox(), '|', get_class($number), '|', get_class($word), '|', get_class($ints), '|',
    get_class($constructedText) === Value::class ? 'same' : 'different', "\n";
