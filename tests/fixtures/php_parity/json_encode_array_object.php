<?php
class Bag extends ArrayObject { public $p = 5; }
class Shown extends ArrayObject implements JsonSerializable { function jsonSerialize(): mixed { return ['own', $this->count()]; } }
echo json_encode(new ArrayObject(['a' => 1, 'b' => [2, new ArrayObject()]])), "\n";
echo json_encode(new ArrayObject([1, 2])), json_encode(new ArrayObject()), "\n";
echo json_encode(new ArrayIterator([3, 'k' => 'v'])), json_encode(new RecursiveArrayIterator([[4]])), "\n";
echo json_encode(new Bag([1])), json_encode(new Bag([1], ArrayObject::STD_PROP_LIST)), "\n";
echo json_encode(new Shown([1, 2])), "\n";
$o = new ArrayObject(); $o[] = 'x'; $o['y'] = null;
echo json_encode(['list' => [$o, $o]], JSON_PRETTY_PRINT), "\n";
