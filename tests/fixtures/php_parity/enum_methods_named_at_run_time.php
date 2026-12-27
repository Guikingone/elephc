<?php
// An enum's `cases()`, `from()` and `tryFrom()` answer to a class or method name known only at
// run time, to callable arrays and to first-class callable syntax.
enum Level: int
{
    case Low = 1;
    case High = 2;
}

enum Plain
{
    case Only;

    public static function own(): string
    {
        return 'own';
    }
}

$class = $argc ? 'Level' : 'Plain';
echo count($class::cases()), $class::from(2)->name, "\n";
var_dump($class::tryFrom(9));
$method = $argc ? 'cases' : 'own';
echo count(Level::$method()), count(Plain::$method()), "\n";
$cases = Level::cases(...);
echo count($cases()), "\n";
$from = [Level::class, 'from'];
echo $from(1)->name, call_user_func([$class, 'from'], 2)->name, "\n";
echo call_user_func('Level::tryFrom', 1)->name, "\n";
$case = $argc ? Level::Low : Plain::Only;
echo count($case::cases()), "\n";
var_dump(is_callable([$class, 'cases']), method_exists($class, 'tryFrom'), method_exists('Plain', 'from'));
$plain = $argc ? 'Plain' : 'Level';
echo $plain::own(), count($plain::cases()), "\n";
try {
    $class::from(7);
} catch (ValueError $e) {
    echo $e->getMessage(), "\n";
}
