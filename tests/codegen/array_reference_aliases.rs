//! Reference aliases stored as array elements: `$r = &$v; $p[] = &$r;`.

use crate::support::*;

#[test]
fn test_an_alias_of_a_variable_can_be_appended_as_a_reference_element() {
    // The variable, its alias and the entry share one cell: the cell must hold the boxed payload
    // the entry reads from its very first promotion. Expected output is `php -n`'s.
    let out = compile_and_run_with_heap_debug(
        r#"<?php
$v = 1;
$r = &$v;
$p = [];
$p[] = &$r;
$v = 2;
echo $p[0], "\n";
$p[0] = 3;
echo $v, " ", $r, "\n";
$r = 9;
echo $p[0], " ", $v, "\n";

function chain() {
    $a = 5;
    $b = &$a;
    $c = &$b;
    $list = [];
    for ($i = 0; $i < 3; $i++) {
        $list[] = &$c;
    }
    $a = 7;
    echo implode(",", $list), "\n";
    $list[1] = 8;
    echo $a, $b, $c, "\n";
    $s = "x";
    $t = &$s;
    $m = ['k' => &$t];
    $s .= "y";
    echo $m['k'], "\n";
}
chain();

class K {
    public array $keep = [];
    public function run() {
        $n = 10;
        $q = &$n;
        $this->keep[] = &$q;
        $n++;
        echo $this->keep[0], "\n";
        $f = function () use (&$q) { $q += 5; };
        $f();
        echo $n, $this->keep[0], "\n";
    }
}
(new K)->run();
"#,
    );
    assert_eq!(out.stdout, "2\n3 3\n9 9\n7,7,7\n888\nxy\n11\n1616\n");
    assert!(
        out.stderr.contains("HEAP DEBUG: leak summary: clean"),
        "expected a clean heap, got: {}",
        out.stderr
    );
}

/// A by-reference `foreach` over a `static` array writes through to the persistent array (php -n):
/// a list, a keyed array, and a method's list, read back on the next call after `unset($v)`.
#[test]
fn test_foreach_by_reference_over_a_static_array_writes_through() {
    let out = compile_and_run(
        r#"<?php
function first() {
    static $arr = [1, 2];
    foreach ($arr as &$v) { $v *= 2; }
    unset($v);
    return $arr;
}
function second() {
    static $n = 0;
    static $rows = ['a' => 1, 'b' => 2];
    foreach ($rows as $k => &$cell) { $cell += ++$n; }
    unset($cell);
    return $rows;
}
class K {
    public function m() {
        static $list = [1, 2, 3];
        foreach ($list as &$x) { $x++; }
        unset($x);
        return $list;
    }
}
echo json_encode(first()), json_encode(first()), json_encode(first()), "\n";
echo json_encode(second()), json_encode(second()), "\n";
$k = new K;
echo json_encode($k->m()), json_encode($k->m()), "\n";
"#,
    );

    assert_eq!(
        out,
        "[2,4][4,8][8,16]\n{\"a\":2,\"b\":4}{\"a\":5,\"b\":8}\n[2,3,4][3,4,5]\n"
    );
}
