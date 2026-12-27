<?php
// Inside `__get()`, a second fetch of the same name is an ordinary read: silent under
// `??`, `isset()` and `empty()`, a warning otherwise.
class Bag
{
    private array $data = ['a' => 1, 'n' => ['k' => 5]];

    public function __get(string $name): mixed
    {
        echo "get $name\n";
        return $this->$name ?? $this->data[$name] ?? 'none';
    }

    public function __isset(string $name): bool
    {
        echo "isset $name\n";
        return true;
    }
}
$bag = new Bag;
var_dump($bag->a, $bag->n['k'], $bag->zz, isset($bag->a), empty($bag->a), $bag->a ?? 'default');

class Fixed
{
    public function __get($name) { $first = $this->a ?? 7; return isset($this->$name['k']) ? 1 : [$first, empty($this->$name)]; }
    public function __isset($name) { return true; }
}
echo json_encode((new Fixed)->a), "\n";

// A declared return type says nothing about the refused read, which never calls the method.
class Typed
{
    public function __get(string $name): string { return $this->$name ?? "<$name>"; }
}
echo (new Typed)->x, "\n";

class TypedIsset
{
    public function __get(string $name): string { return $this->x ?? "[$name]"; }
    public function __isset(string $name): bool { return true; }
}
echo (new TypedIsset)->x, "\n";

// The mode covers the probe only: the method's own body and later reads still warn.
class Loud
{
    public function __get($name)
    {
        if ($name === 'inner') {
            return $this->inner;
        }
        if ($name === 'boom') {
            throw new RuntimeException('boom');
        }
        $quiet = $this->inner ?? 'null';
        try {
            $this->boom ?? 1;
        } catch (RuntimeException $e) {
            echo $e->getMessage(), "\n";
        }
        return [$quiet, $this->$name];
    }
}
set_error_handler(function ($level, $message) { echo "warning: $message\n"; return true; });
var_dump((new Loud)->outer);

// The private slot of an ancestor and an uninitialized typed one are silent too.
class Slots
{
    private int $typed;
    public function __construct() { unset($this->typed); }
    public function __get($name) { return $this->typed ?? 'unset'; }
}
echo (new Slots)->typed, "\n";
