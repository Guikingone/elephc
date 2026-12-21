//! Purpose:
//! Regression tests for the value a variable assignment abandons when the destructor of the
//! value it replaces throws.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - php stores the new value before it destroys the old one, so the new value stays owned by
//!   the variable. The release here precedes the store, and the throw path frees the value the
//!   store would have installed (`pending_store_value` in `local_stores.rs`).
//! - Expected stdout is real PHP 8.5 output (`php -n`); the heap must end clean.

use crate::support::*;

/// Overwriting a boxed array local with null while a nested destructor throws leaks nothing.
#[test]
fn test_overwrite_with_throwing_destructor_frees_the_new_value() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class Dummy { public int $a = 1; }
class Node { public ?Node $next = null; public function __construct(public bool $fail = false) {}
 public function __destruct() { if ($this->fail) { throw new LogicException("x"); } } }
function build(): array { $m = new Node(); $m->next = new Node(true); return [$m]; }
function r(){ try { $t = build(); $t = null; } catch (Throwable $e) { echo "c\n"; } }
r();
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "c\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// A deeper tree with destructors that throw at several levels, repeated and nested in a
/// destructor, ends with a clean heap and the same output as php.
#[test]
fn test_nested_throwing_destructors_leave_a_clean_heap() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class Leaf { public function __construct(public string $n, public bool $fail = false) {}
 public function __destruct() { echo "d:", $this->n, "\n"; if ($this->fail) { throw new RuntimeException($this->n); } } }
class Node { public array $kids = []; public ?Node $next = null; public function __construct(public string $n, public bool $fail = false) {}
 public function __destruct() { echo "n:", $this->n, "\n"; if ($this->fail) { throw new LogicException($this->n); } } }
function chain(?Throwable $e): string { $s = ""; while ($e !== null) { $s .= $e->getMessage() . ";"; $e = $e->getPrevious(); } return $s; }

// three levels: hash > object > array > object, destructors throw at two depths
function build(): array {
  $deep = new Node("deep", true);
  $deep->kids = [new Leaf("l1"), new Leaf("l2", true), new Leaf("l3")];
  $mid = new Node("mid");
  $mid->kids = ["a" => $deep, "b" => new Leaf("b", true)];
  $mid->next = new Node("midnext", true);
  return ["x" => $mid, "y" => [new Leaf("y0"), new Leaf("y1", true)], "z" => new Leaf("z")];
}
try { $t = build(); $t = null; echo "not reached\n"; } catch (Throwable $e) { echo "caught:", chain($e), "\n"; }
echo "after1\n";
// repeated, catch inside a destructor must stay independent of the outer flag state
class Guard { public function __destruct() { try { $x = new Leaf("inner", true); $x = null; } catch (Throwable $e) { echo "guard caught:", $e->getMessage(), "\n"; } } }
try { $r = [new Guard(), new Node("outer", true), new Guard()]; $r = null; } catch (Throwable $e) { echo "caught:", chain($e), "\n"; }
echo "after2\n";
for ($i = 0; $i < 3; $i++) { try { $t = build(); unset($t); } catch (Throwable $e) { echo $i, ":", chain($e), "\n"; } }
echo "done\n";
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "n:mid\nn:deep\nd:l1\nd:l2\nd:l3\nd:b\nn:midnext\nd:y0\nd:y1\nd:z\ncaught:y1;midnext;b;l2;deep;\nafter1\nd:inner\nguard caught:inner\nn:outer\nd:inner\nguard caught:inner\ncaught:outer;\nafter2\nn:mid\nn:deep\nd:l1\nd:l2\nd:l3\nd:b\nn:midnext\nd:y0\nd:y1\nd:z\n0:y1;midnext;b;l2;deep;\nn:mid\nn:deep\nd:l1\nd:l2\nd:l3\nd:b\nn:midnext\nd:y0\nd:y1\nd:z\n1:y1;midnext;b;l2;deep;\nn:mid\nn:deep\nd:l1\nd:l2\nd:l3\nd:b\nn:midnext\nd:y0\nd:y1\nd:z\n2:y1;midnext;b;l2;deep;\ndone\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
