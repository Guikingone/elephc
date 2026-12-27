<?php
// `$copy[$k] = &$other` replaces the element of the copy: the reference the original array still
// holds, and the variable behind it, keep their value.
function rebind($values, $key) {
    $stub = null;
    $values[$key] = &$stub;
    unset($stub);
    $values[$key] = 'new';
    return $values;
}

function rebindTyped(array $values, string $key): array {
    $stub = 1;
    $values[$key] = &$stub;
    $stub = 2;
    return [$values[$key], $values];
}

// The shape of Symfony's VarCloner: a queue whose hard references are replaced by stubs.
function detach(array $var): array {
    $queue = [[$var]];
    $stub = null;
    $len = 2;
    for ($i = 0; $i < $len; ++$i) {
        $values = $queue[$i];
        foreach ($values as $k => $v) {
            if (ReflectionReference::fromArrayElement($values, $k)) {
                $values[$k] = &$stub;
                unset($stub);
                $values[$k] = new stdClass;
            }
            if ($i === 0) {
                $queue[1] = $v;
            }
        }
        $queue[$i] = $values;
    }
    return $queue;
}

$s = 5;
$hash = ['c' => &$s, 'd' => 3];
var_dump(rebind($hash, 'c'), $hash, $s);
$list = [&$s, 4];
var_dump(rebind($list, 0), $list, $s);
var_dump(rebindTyped($hash, 'c'), $s);

$boxed = $argc ? [&$s, 3] : 5;
$other = 1;
$boxed[0] = &$other;
$other = 9;
var_dump($boxed, $s);
$boxed[0] = 'through';
var_dump($other);

$queue = detach(['a' => 1, 'c' => &$s]);
var_dump($s, $hash, $queue[1]);
