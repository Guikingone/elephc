//! Purpose:
//! A constructor-promoted by-reference property of a declared type keeps its cell alive.
//!
//! Called from:
//! - The executable runtime ownership suite in CI.
//!
//! Key details:
//! - The object escapes the frame whose local it was bound to, so a borrowed cell is a
//!   use-after-free. Expected output comes from `php -n` 8.5.10.

use crate::support::*;

/// String, int, array, object and nullable cells outlive their frames, clone and unset.
#[test]
fn test_typed_promoted_reference_property_owns_its_cell() {
    let source = r#"<?php
class S { public function __construct(public string &$t) {} }
class I { public function __construct(public int &$n) {} }
class A { public function __construct(public array &$a) {} }
class O { public function __construct(public ?stdClass &$o) {} }
class N { public function __construct(public ?string &$t = null) {} }
class H { public string $s = 'st'; public static string $st = 'static'; public array $l = ['el']; }
function s(): S { $v = str_repeat('y', 2); $p = new S($v); $v .= 'z'; return $p; }
function i(): I { $v = 40; $p = new I($v); $v += 2; return $p; }
function a(): A { $v = [str_repeat('q', 3)]; $p = new A($v); $v[] = 'w'; return $p; }
function o(): O { $v = new stdClass; $v->k = str_repeat('o', 2); $p = new O($v); return $p; }
function n(): N { $v = null; $p = new N($v); $v = str_repeat('n', 2); return $p; }
function two(): array { $v = str_repeat('t', 2); return [new S($v), new S($v)]; }
function churn() { $x = []; for ($i = 0; $i < 50; $i++) { $x[] = str_repeat('#', 2); } return count($x); }
function g(): S { static $k = 'kept'; return new S($k); }
function prop(): S { $h = new H; $p = new S($h->s); $h->s = 'changed'; return $p; }
function sprop(): S { $p = new S(H::$st); H::$st .= '!'; return $p; }
function omitted(): N { return new N(); }
for ($r = 0; $r < 3; $r++) {
    $s = s(); $i = i(); $a = a(); $o = o(); $n = n(); $pair = two(); $t1 = $pair[0]; $t2 = $pair[1]; churn();
    echo $s->t, ' ', $i->n, ' ', implode(',', $a->a), ' ', $o->o->k, ' ', $n->t, ' ';
    $t1->t .= '1'; echo $t2->t, ' ';
    $c = clone $s; $c->t .= 'c'; echo $s->t, ':', $c->t, ' ';
    unset($t1->t); echo $t2->t, ' ';
    echo g()->t, ' ', prop()->t, ' ', var_export(omitted()->t, true), "\n";
}
var_dump($s);
"#;
    let output = compile_and_run_with_heap_debug(source);
    assert!(output.success, "stdout={} stderr={}", output.stdout, output.stderr);
    assert_eq!(output.stdout, r#"yyz 42 qqq,w oo nn tt1 yyz:yyzc tt1 kept changed NULL
yyz 42 qqq,w oo nn tt1 yyz:yyzc tt1 kept changed NULL
yyz 42 qqq,w oo nn tt1 yyz:yyzc tt1 kept changed NULL
object(S)#7 (1) {
  ["t"]=>
  string(3) "yyz"
}
"#);
    assert!(output.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", output.stderr);
}
