//! Purpose:
//! Regression tests for `IteratorAggregate` objects whose `getIterator()` returns another aggregate,
//! as a Symfony form does.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime` through Rust's test harness.
//!
//! Key details:
//! - Every expected output is php 8.5's own, and every program must end with a clean heap.

use crate::support::compile_and_run_with_heap_debug;

/// Runs each fixture under the heap checker and compares its output with php's.
fn assert_cases(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        let out = compile_and_run_with_heap_debug(source);
        assert!(out.success, "program failed: {}\n{source}", out.stderr);
        assert_eq!(out.stdout, *expected, "{source}");
        assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}\n{source}", out.stderr);
    }
}

/// `foreach` and `yield from` ask for an iterator until they hold one, whatever the static type of
/// the source.
#[test]
fn test_foreach_unwraps_every_level_of_aggregates() {
    assert_cases(&[
        (
            r####"<?php class A implements IteratorAggregate { function __construct(private $i) {} function getIterator(): Traversable { return $this->i; } }
function it($f) { foreach ($f as $k => $c) echo $k, $c, "|"; echo "\n"; }
function tr(Traversable $f) { foreach ($f as $k => $c) echo $k, $c, "|"; echo "\n"; }
function gen() { yield 'g' => 1; yield 'h' => 2; }
it(new A(new ArrayIterator([1, 2]))); it(new A(new A(new ArrayIterator([3, 4])))); tr(new A(new A(new A(new ArrayIterator([5]))))); tr(new A(new A(gen()))); it(new A(new ArrayObject([7])));"####,
            r####"01|12|
03|14|
05|
g1|h2|
07|
"####,
        ),
        (
            r####"<?php
class OrderedHashMapIterator implements \Iterator
{
    private int $cursor = 0;
    private int $cursorId;
    private ?string $key = null;
    /** @var TValue|null */
    private mixed $current = null;

    /**
     * @param TValue[]        $elements       The elements of the map, indexed by their
     *                                        keys
     * @param list<string>    $orderedKeys    The keys of the map in the order in which
     *                                        they should be iterated
     * @param array<int, int> $managedCursors An array from which to reference the
     *                                        iterator's cursor as long as it is alive.
     *                                        This array is managed by the corresponding
     *                                        {@link OrderedHashMap} instance to support
     *                                        recognizing the deletion of elements.
     */
    public function __construct(
        private array &$elements,
        private array &$orderedKeys,
        private array &$managedCursors,
    ) {
        $this->cursorId = \count($managedCursors);

        $this->managedCursors[$this->cursorId] = &$this->cursor;
    }

    public function __serialize(): array
    {
        throw new \BadMethodCallException('Cannot serialize '.__CLASS__);
    }

    public function __unserialize(array $data): void
    {
        throw new \BadMethodCallException('Cannot unserialize '.__CLASS__);
    }

    /**
     * Removes the iterator's cursors from the managed cursors of the
     * corresponding {@link OrderedHashMap} instance.
     */
    public function __destruct()
    {
        // Use array_splice() instead of unset() to prevent holes in the
        // array indices, which would break the initialization of $cursorId
        array_splice($this->managedCursors, $this->cursorId, 1);
    }

    public function current(): mixed
    {
        return $this->current;
    }

    public function next(): void
    {
        ++$this->cursor;

        if (isset($this->orderedKeys[$this->cursor])) {
            $this->key = $this->orderedKeys[$this->cursor];
            $this->current = $this->elements[$this->key];
        } else {
            $this->key = null;
            $this->current = null;
        }
    }

    public function key(): mixed
    {
        return $this->key;
    }

    public function valid(): bool
    {
        return null !== $this->key;
    }

    public function rewind(): void
    {
        $this->cursor = 0;

        if (isset($this->orderedKeys[0])) {
            $this->key = $this->orderedKeys[0];
            $this->current = $this->elements[$this->key];
        } else {
            $this->key = null;
            $this->current = null;
        }
    }
}
class OrderedHashMap implements \ArrayAccess, \IteratorAggregate, \Countable
{
    /**
     * The keys of the map in the order in which they were inserted or changed.
     *
     * @var list<string>
     */
    private array $orderedKeys = [];

    /**
     * References to the cursors of all open iterators.
     *
     * @var array<int, int>
     */
    private array $managedCursors = [];

    /**
     * Creates a new map.
     *
     * @param TValue[] $elements The initial elements of the map, indexed by their keys
     */
    public function __construct(
        private array $elements = [],
    ) {
        // the explicit string type-cast is necessary as digit-only keys would be returned as integers otherwise
        $this->orderedKeys = array_map(strval(...), array_keys($elements));
    }

    public function offsetExists(mixed $key): bool
    {
        return isset($this->elements[$key]);
    }

    public function offsetGet(mixed $key): mixed
    {
        if (!isset($this->elements[$key])) {
            throw new \OutOfBoundsException(\sprintf('The offset "%s" does not exist.', $key));
        }

        return $this->elements[$key];
    }

    public function offsetSet(mixed $key, mixed $value): void
    {
        if (null === $key) {
            $this->elements[] = $value;
            $key = array_key_last($this->elements);
            $this->orderedKeys[] = (string) $key;
        } elseif (!\array_key_exists($key, $this->elements)) {
            $this->orderedKeys[] = (string) $key;
        }

        $this->elements[$key] = $value;
    }

    public function offsetUnset(mixed $key): void
    {
        if (false !== ($position = array_search((string) $key, $this->orderedKeys))) {
            array_splice($this->orderedKeys, $position, 1);
            unset($this->elements[$key]);

            foreach ($this->managedCursors as $i => $cursor) {
                if ($cursor >= $position) {
                    --$this->managedCursors[$i];
                }
            }
        }
    }

    public function getIterator(): \Traversable
    {
        return new OrderedHashMapIterator($this->elements, $this->orderedKeys, $this->managedCursors);
    }

    public function count(): int
    {
        return \count($this->elements);
    }
}
interface FI extends \ArrayAccess, \Traversable, \Countable { function getName(): string; }
class F implements \IteratorAggregate, FI { private OrderedHashMap $children; function __construct(private string $n) { $this->children = new OrderedHashMap(); }
 function getName(): string { return $this->n; } function getIterator(): \Traversable { return $this->children; } function count(): int { return count($this->children); }
 function offsetExists(mixed $k): bool { return isset($this->children[$k]); } function offsetGet(mixed $k): mixed { return $this->children[$k]; } function offsetSet(mixed $k, mixed $v): void { $this->children[$k] = $v; } function offsetUnset(mixed $k): void { unset($this->children[$k]); } }
class Col { function conf(FI $f, int $d = 0): void { echo str_repeat(' ', $d), $f->getName(), count($f), "\n"; foreach ($f as $c) { $this->conf($c, $d + 1); } } }
function it($f) { foreach ($f as $k => $c) { echo $k, '=', $c->getName(), ' '; } echo "\n"; }
$f = new F('root'); $f['content'] = new F('content'); $f['b'] = new F('b'); $f['b']['x'] = new F('x');
(new Col)->conf($f); it($f); foreach ($f as $k => $c) { echo $k; foreach ($f as $k2 => $c2) echo '-', $k2; if ($k === 'content') unset($f['content']); } echo "\n"; it($f);"####,
            "root2\n content0\n b1\n  x0\ncontent=content b=b \ncontent-content-bb-b\nb=b \n",
        ),
    ]);
}

/// `iterator_to_array`, `iterator_count`, `iterator_apply` and `IteratorIterator` unwrap nested
/// aggregates and release each level.
#[test]
fn test_spl_iterator_functions_unwrap_every_level_of_aggregates() {
    assert_cases(&[
        (
            r####"<?php class A implements IteratorAggregate { function __construct(private $i) {} function getIterator(): Traversable { return $this->i; } } class N implements IteratorAggregate { function getIterator(): Traversable { return new A(new ArrayIterator([1, 2])); } }
$a = new A(new ArrayIterator([5])); $b = new A($a);
for ($i = 0; $i < 3; $i++) { echo count(iterator_to_array($a)), count(iterator_to_array($b, false)), iterator_count($a), iterator_count($b), iterator_count(new N), implode(iterator_to_array(new N)), iterator_apply($b, fn() => true); foreach (new IteratorIterator($b) as $v) echo $v; foreach (new IteratorIterator(new N) as $v) echo $v; foreach (new N as $v) echo $v; }
foreach (new LimitIterator(new IteratorIterator(new N), 1) as $v) echo $v;"####,
            r####"1111212151212111121215121211112121512122"####,
        ),
    ]);
}

/// `iterator_apply` tests any value its callback returns for truth and frees it.
#[test]
fn test_iterator_apply_tests_and_releases_any_callback_result() {
    assert_cases(&[
        (
            r####"<?php function mx(mixed $x): mixed { return $x; } function st(): string { return "a"; } function ar(): array { return [1]; } function nu(): ?array { return null; } function ob(): object { return new stdClass; } function st0(): string { return "0"; }
$a = new ArrayIterator([1, 2, 3]); $big = str_repeat("x", 9);
echo iterator_apply($a, 'mx', [$big]), iterator_apply($a, 'mx', [[1]]), iterator_apply($a, 'mx', [0]), iterator_apply($a, 'st'), iterator_apply($a, 'ar'), iterator_apply($a, 'nu'), iterator_apply($a, 'ob'), iterator_apply($a, 'st0');
foreach (['st', 'ar', 'nu', 'ob', 'st0'] as $f) echo iterator_apply($a, $f); echo iterator_apply($a, fn() => "s"), iterator_apply($a, fn() => []), iterator_apply($a, fn($q) => $q, [$a]), iterator_apply($a, fn() => 1.5), strlen($big), "\n";"####,
            r####"331331313313131339
"####,
        ),
    ]);
}
