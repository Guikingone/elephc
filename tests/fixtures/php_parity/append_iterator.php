<?php
class T implements Iterator {
    private $i = 0;
    function __construct(private string $n, private array $v) {}
    function rewind(): void { echo "$this->n.rewind "; $this->i = 0; }
    function valid(): bool { echo "$this->n.valid "; return $this->i < count($this->v); }
    function current(): mixed { echo "$this->n.current "; return $this->v[$this->i]; }
    function key(): mixed { echo "$this->n.key "; return "$this->n$this->i"; }
    function next(): void { echo "$this->n.next "; $this->i++; }
    function __destruct() { echo "~$this->n "; }
}
function show($a) { echo "\n  "; var_dump($a->valid(), $a->key(), $a->current(), $a->getIteratorIndex(), $a->getInnerIterator() === null); }
function run() {
    $a = new AppendIterator;
    show($a);
    $a->append(new T('e', [])); show($a);
    $a->append(new T('a', [1, 2])); show($a);
    $a->append(new T('b', [3])); show($a);
    foreach ($a as $k => $v) echo "\n[$k=>$v]";
    show($a);
    $a->append(new T('c', [null, false])); show($a);
    $a->next(); $a->next(); $a->next(); show($a);
    $a->append(new T('d', [7]));
    foreach ($a as $k => $v) { echo "\n[$k=>", var_export($v, true), "@", $a->getIteratorIndex(), "]"; if ($k === 'b0') $a->append(new T('f', [9])); }
    $l = $a->getArrayIterator();
    echo get_class($l), count($l), $l === $a->getArrayIterator() ? 'same' : 'other', "\n";
    unset($l[1]);
    foreach ($a as $k => $v) echo "\n[$k]";
    echo "\n"; $a->rewind(); echo "end\n";
}
run(); echo "\nafter\n";
class Sub extends AppendIterator { public $log = []; function current(): mixed { $this->log[] = 'c'; return parent::current(); } function valid(): bool { $this->log[] = 'v'; return parent::valid(); } }
$s = new Sub; $s->append(new ArrayIterator([1, 2])); $s->append(new ArrayIterator(['x' => 3]));
foreach ($s as $k => $v) echo "$k=>$v "; echo implode($s->log), "\n"; echo implode(',', iterator_to_array($s, false)), "\n";
$g = new AppendIterator; $g->append((function () { yield 'g' => 1; yield 'h' => 2; })()); foreach ($g as $k => $v) echo "$k=>$v ";
unset($s, $g, $k, $v);
$before = spl_object_id(new stdClass);
for ($i = 0; $i < 3; $i++) { $a = new AppendIterator; $a->append(new ArrayIterator([$i])); $a->append(new EmptyIterator); foreach ($a as $v); unset($a); }
echo "\n", spl_object_id(new stdClass) - $before, "\n";
$l = new ArrayIterator([1]); $l->next(); $l->next(); $l->append(2); var_dump($l->valid(), $l->current());
