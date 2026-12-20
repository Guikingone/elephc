//! Purpose:
//! Pins the idle-hook proofs of `__rt_cleanup_invoke`: an object free skips the protected
//! boundary for the destructor, WeakMap and eval hooks only while they have nothing to run.
//!
//! Called from:
//! - `cargo test` through Rust's test harness (runtime GC integration suite).
//!
//! Key details:
//! - A class without `__destruct`, an unobserved key and string children release on the fast
//!   paths; a throwing destructor (also nested in an array) and an observed WeakMap key must
//!   keep their boundary and behave as php does.

use crate::support::*;

/// Mixes boundary-free and protected releases in one program and compares with php's output.
#[test]
fn test_cleanup_invoke_idle_hooks_keep_destructor_and_weakmap_semantics() {
    let out = compile_and_run(
        r#"<?php
class Boom { public function __destruct() { throw new RuntimeException("boom"); } }
class Quiet { public string $s = "quiet"; public array $a = [1, 2]; public ?Quiet $next = null; }
class Holder { public $d; public string $s = "held"; }
$caught = 0;
for ($i = 0; $i < 3; $i++) {
    try { $h = new Holder; $h->d = new Boom; $h = null; } catch (RuntimeException $e) { $caught++; }
}
echo "caught=", $caught, "\n";
$sum = 0;
for ($i = 0; $i < 2000; $i++) { $q = new Quiet; $q->next = new Quiet; $sum += strlen($q->s . $q->next->s); $q = null; }
echo "sum=", $sum, "\n";
$o = new Quiet; $w = WeakReference::create($o); echo $w->get() === $o ? "live" : "gone", "\n"; $o = null; echo $w->get() === null ? "gone" : "live", "\n";
$k = new Quiet; $m = new WeakMap; $m[$k] = "v"; echo count($m), "\n"; $k = null; echo count($m), "\n";
try { $arr = [new Quiet, [new Boom, new Quiet]]; $arr = null; } catch (RuntimeException $e) { echo "nested:", $e->getMessage(), "\n"; }
"#,
    );
    assert_eq!(out, "caught=3\nsum=20000\nlive\ngone\n1\n0\nnested:boom\n");
}
