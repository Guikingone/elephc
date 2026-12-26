<?php
class Agg implements IteratorAggregate { function getIterator(): Iterator { return new ArrayIterator([1,2]); } }
class It implements Iterator { private $i=0; function current(): mixed {return $this->i;} function key(): mixed {return $this->i;} function next(): void {$this->i++;} function rewind(): void {$this->i=0;} function valid(): bool {return $this->i<2;} }
function w($m) { try { foreach ($m as $k => &$v) { $v = $v . 'x'; } unset($v); echo "done\n"; } catch (Throwable $e) { echo get_class($e), ':', $e->getMessage(), "\n"; } return $m; }
print_r(w(new ArrayObject([1, 2]))->getArrayCopy());
print_r(w(new ArrayIterator(['a' => 1]))->getArrayCopy());
w(new Agg); w(new It); w((function () { yield 1; })());
w((object)['p' => 1]); w([1, 'k' => 2]);

