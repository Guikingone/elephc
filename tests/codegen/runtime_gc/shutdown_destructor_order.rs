//! Purpose:
//! Pins php's shutdown destructor order: sole-owner variables newest first, then every other
//! live object by creation order, all with the globals still intact.
//!
//! Called from:
//! - Executable runtime ownership tests in CI on every host target.
//!
//! Key details:
//! - Expected output comes from `php -n` on the same sources.

use crate::support::*;

/// A variable nothing else owns is destroyed newest first; a shared one, an array member and a
/// cycle follow in creation order.
#[test]
fn test_shutdown_destroys_sole_owners_newest_first_then_the_rest_by_creation() {
    let output = compile_and_run_with_heap_debug(r#"<?php
class D {
    public function __construct(public string $n, public mixed $peer = null) {}
    public function __destruct() { echo $this->n, "|"; }
}
function make(): D { return new D("made"); }
$a = new D("a");
$b = new D("b");
$shared = new D("shared");
$alias = $shared;
$holder = [new D("inarr")];
$c = new D("c");
$cycle1 = new D("cy1");
$cycle2 = new D("cy2", $cycle1);
$cycle1->peer = $cycle2;
$d = make();
echo "end|";
"#);
    assert!(output.success, "stdout={} stderr={}", output.stdout, output.stderr);
    assert_eq!(output.stdout, "end|made|c|b|a|shared|inarr|cy1|cy2|");
    assert!(output.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", output.stderr);
}

/// A destructor sees every global that is still alive: variables destroyed earlier are gone, the
/// rest are intact until all destructors have run.
#[test]
fn test_shutdown_destructors_see_the_globals_that_are_still_alive() {
    let output = compile_and_run_with_heap_debug(r#"<?php
class D {
    public function __construct(public string $n, public mixed $peer = null) {}
    public function __destruct() {
        echo $this->n, ":",
            isset($GLOBALS['a']) ? "a" : "-", isset($GLOBALS['b']) ? "b" : "-", isset($GLOBALS['c']) ? "c" : "-",
            isset($GLOBALS['shared']) ? "s" : "-", isset($GLOBALS['arr']) ? "r" : "-", "|";
    }
}
$a = new D("a");
$b = new D("b");
$shared = new D("shared");
$alias = $shared;
$arr = [new D("inarr")];
$c = new D("c");
$cycle1 = new D("cy1");
$cycle2 = new D("cy2", $cycle1);
$cycle1->peer = $cycle2;
echo "end|";
"#);
    assert!(output.success, "stdout={} stderr={}", output.stdout, output.stderr);
    assert_eq!(
        output.stdout,
        "end|c:ab-sr|b:a--sr|a:---sr|shared:---sr|inarr:---sr|cy1:---sr|cy2:---sr|"
    );
    assert!(output.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", output.stderr);
}
