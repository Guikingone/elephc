<?php
// An unpacked array's string keys reach a method's variadic as keys, whatever its declared element
// type and however the method is called.
interface Joins
{
    public function join(string ...$parts): string;
}

trait Sums
{
    public function sum(int ...$numbers): array
    {
        return $numbers;
    }
}

class Joiner implements Joins
{
    use Sums;

    public array $built;

    public function __construct(string ...$built)
    {
        $this->built = $built;
    }

    public function join(string ...$parts): string
    {
        $text = '';
        foreach ($parts as $key => $part) {
            $text .= "$key=$part;";
        }
        return $text . count($parts) . ($parts[0] ?? '-') . strlen((string) end($parts));
    }

    public static function make(string ...$parts): array
    {
        return $parts;
    }

    public function __invoke(string ...$parts): array
    {
        return $parts;
    }

    public function forward(string ...$parts): string
    {
        return $this->join(...$parts);
    }

    public function rest(int $first = 1, int ...$others): array
    {
        return [$first, $others];
    }

    public function plain(...$values): array
    {
        return $values;
    }
}

class Louder extends Joiner
{
    public function join(string ...$parts): string
    {
        return '!' . parent::join(...$parts);
    }
}

function through(Joins $joins, array $hash): string
{
    return $joins->join(...$hash);
}

$hash = json_decode('{"a":1,"b":"x"}', true);
$numbers = json_decode('{"b":1,"c":"2"}', true);
$joiner = new Joiner(...$hash);
echo json_encode($joiner->built), "\n";
$class = $argc ? 'Joiner' : 'Louder';
echo json_encode((new $class(...$hash))->built), "\n";
echo $joiner->join(...$hash), ' ', $joiner->join('z', ...$hash), ' ', $joiner->join('p', 'q'), "\n";
echo $joiner->forward(...$hash), ' ', $joiner->forward('p', 'q'), "\n";
echo through($joiner, $hash), ' ', through(new Louder(), $hash), ' ', through($joiner, ['l', 'm']), "\n";
echo json_encode(Joiner::make(...$hash)), json_encode($joiner(...$hash)), "\n";
echo json_encode($joiner->sum(...$numbers)), json_encode($joiner->sum(...array_values($numbers))), "\n";
echo json_encode($joiner->rest(...$numbers)), json_encode($joiner->rest(...[1, 2, 3])), "\n";
echo json_encode($joiner->plain(...$hash)), json_encode($joiner->plain(...[7, 8], ...$hash)), "\n";
$join = $joiner->join(...);
echo $join(...['q' => 'w']), ' ', call_user_func_array([$joiner, 'join'], ['q' => 'w']), "\n";
