//! Purpose:
//! Exceptions stored in arrays are released with the array.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime throwable_array_elements`.
//!
//! Key details:
//! - A throwable has its own heap kind; the array writers must tag its container as holding
//!   objects, or the container is freed without releasing it.

use crate::support::*;

/// Appending to or writing into an empty, a scalar and a keyed array frees every exception, and
/// php's object numbers are reused at once.
#[test]
fn arrays_release_the_exceptions_they_hold() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
class Failure extends LogicException {}
function append(): void { $a = []; $a[] = new LogicException('a'); $a[] = new Failure('b'); }
function drop(): void { $a = []; $a[] = new LogicException('a'); unset($a); }
function overwrite(): void { $a = []; $a[] = new LogicException('a'); $a[0] = 1; }
function indexed(): void { $a = []; $a[0] = new LogicException('a'); $a[5] = new Failure('b'); $a[] = new Failure('c'); }
function keyed(): void { $a = ['k' => 1]; $a['k'] = new LogicException('a'); $a[] = new Failure('b'); }
function caught(): int { $a = []; try { throw new Failure('x'); } catch (Failure $e) { $a[] = $e; } return count($a); }
for ($i = 0; $i < 3; $i++) { append(); drop(); overwrite(); indexed(); keyed(); caught(); }
echo spl_object_id(new stdClass);
"#,
    );
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "1");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
