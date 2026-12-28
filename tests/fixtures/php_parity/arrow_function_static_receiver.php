<?php
// An arrow function captures the variable that names the class of a static property.
class A { public static $p = 1; public static $list = ['k' => 2]; }
class B { public static $p = 10; public static $list = ['k' => 20]; }
function readers(string $class): array
{
    return [
        fn() => $class::$p,
        fn() => $class::$list['k'] ?? 'none',
        fn() => isset($class::$list['none']),
        fn() => $class::$p = 5,
        fn() => $class::$p += 2,
        fn() => $class::$list['n'] = 7,
        fn() => fn() => $class::$p,
    ];
}
foreach (['A', 'B'] as $class) {
    foreach (readers($class) as $reader) {
        $value = $reader();
        echo json_encode($value instanceof Closure ? $value() : $value), ' ';
    }
    echo json_encode($class::$list), "\n";
}
