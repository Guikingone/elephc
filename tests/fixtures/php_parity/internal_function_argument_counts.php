<?php
// Arguments collected by a variadic reach an internal function called by name in a hash.
function attempt($function, ...$arguments) {
    try {
        return $function(...$arguments);
    } catch (Throwable $error) {
        return get_class($error) . ': ' . $error->getMessage();
    }
}
foreach (['strlen', 'ucwords', 'min', 'strtr', 'array_keys', 'preg_replace'] as $name) {
    echo json_encode(attempt($name)), "\n";
}
echo json_encode(attempt('strlen', 'a', 'b')), "\n";
echo json_encode(attempt('strtr', 'a')), "\n";
echo json_encode(attempt('preg_replace', '/a/')), "\n";
echo json_encode(attempt('sort')), "\n";
echo json_encode(attempt('strlen', string: 'abc')), "\n";
echo json_encode(attempt('strlen', nope: 'abc')), "\n";
echo json_encode(attempt('strlen', string: 'abc', nope: 1)), "\n";
echo json_encode(attempt('max', 3, 9, 4)), "\n";
echo json_encode(attempt(strlen(...))), "\n";
