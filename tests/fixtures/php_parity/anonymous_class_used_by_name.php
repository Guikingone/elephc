<?php
// The name `get_class()` gives an anonymous class works wherever a class name is accepted.
interface Marker {}
class Base { public static function origin() { return static::class === self::class ? 'base' : 'child'; } }
$object = new class extends Base implements Marker {
    static function make() { return 'made'; }
    const X = 3;
    public static $p = 4;
};
$class = get_class($object);
function show(int $case, callable $probe): void
{
    try {
        $shown = json_encode($probe());
    } catch (Throwable $error) {
        $shown = get_class($error) . ': ' . strstr($error->getMessage() . "\0", "\0", true);
    }
    echo $case, ' ', $shown, "\n";
}
show(1, fn() => class_exists($class));
show(2, fn() => method_exists($class, 'make'));
show(3, fn() => class_parents($class));
show(4, fn() => class_implements($class));
show(5, fn() => get_parent_class($class));
show(6, fn() => [is_a($class, $class, true), is_a($class, 'Base', true), is_subclass_of($class, $class)]);
show(7, fn() => get_class_methods($class));
show(8, fn() => count((new ReflectionClass($class))->getMethods()));
show(9, fn() => get_class(new $class) === $class);
show(10, fn() => $class::make());
show(11, fn() => $class::X);
show(12, fn() => [constant("$class::X"), defined("$class::X"), defined("$class::Y")]);
show(13, fn() => $class::$p);
show(14, fn() => $object instanceof $class);
show(15, fn() => [is_callable([$class, 'make']), is_callable("$class::make"), is_callable([$class, 'none'])]);
show(16, fn() => [call_user_func([$class, 'make']), call_user_func("$class::make")]);
show(17, fn() => [[$class, 'make'](), ("$class::make")(), [$class, 'origin']()]);
show(18, fn() => array_map([$class, 'make'], [1]));
show(19, fn() => (new ReflectionMethod($class, 'make'))->invoke(null));
show(20, fn() => [property_exists($class, 'p'), get_class_vars($class)]);
show(21, fn() => class_exists('class@anonymous'));
show(22, fn() => call_user_func([$class, 'none']));
show(23, fn() => constant("$class::Y"));
