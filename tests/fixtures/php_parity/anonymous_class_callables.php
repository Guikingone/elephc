<?php
// Enough callables for the shared lookup tables, one class of them anonymous.
class A { static function m0() { return 0; } static function m1() { return 1; } static function m2() { return 2; }
    static function m3() { return 3; } static function m4() { return 4; } static function m5() { return 5; }
    static function m6() { return 6; } static function m7() { return 7; } static function m8() { return 8; } }
$object = new class { static function make() { return 'made'; } function own() { return 'own'; } };
function call(mixed $callable) {
    try {
        return is_callable($callable) ? call_user_func($callable) : 'not callable';
    } catch (Throwable $error) {
        return get_class($error) . ': ' . strstr($error->getMessage() . "\0", "\0", true);
    }
}
$class = get_class($object);
foreach (['A::m0', 'A::m8', "$class::make", strtoupper($class) . '::MAKE', "$class::none", 'class@anonymous::make'] as $name) {
    var_dump(call($name));
}
foreach ([['A', 'm3'], [$class, 'make'], [$object, 'own'], [$object, 'make'], ['class@anonymous', 'make']] as $pair) {
    var_dump(call($pair));
}
