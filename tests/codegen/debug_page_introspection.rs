//! Purpose:
//! End-to-end regressions for what a framework's debug pages ask of a program: traces with
//! arguments, class relations of closures, file information by computed method name, enum
//! reflection, and the connection state functions.
//!
//! Called from:
//! - `cargo test --test codegen_tests_oop debug_page_introspection` through Rust's test harness.
//!
//! Key details:
//! - Every expected text is the output of `php` 8.5 on the same source.

use crate::support::*;

/// A callee that may take its arguments by reference turns the caller's locals into reference
/// cells: the trace still lists the values, not the cells (Symfony's `callListeners()` frames).
#[test]
fn test_trace_args_of_reference_cells() {
    let out = compile_and_run(
        r##"<?php
class Hit extends Exception {}
function report(Throwable $e): void {
    foreach ($e->getTrace() as $t) {
        if ($t['function'] !== 'walk') { continue; }
        foreach ($t['args'] as $a) { echo is_object($a) ? get_class($a) : (is_array($a) ? 'array' . count($a) : var_export($a, true)), ' '; }
        echo "\n";
    }
}
class D {
    function walk(iterable $all, string $name, object $event): void {
        foreach ($all as $f) { if ($name === 'none') { return; } $f($event, $name, $this); }
        if ($name === 'late') { throw new Hit; }
        echo "done\n";
    }
}
$plain = function ($e, $n) { if ($n === 'now') { throw new Hit; } };
$cell = function (&$e, &$n) { if ($n === 'ref') { throw new Hit; } };
foreach (['now', 'late', 'ref', 'none', 'end'] as $name) {
    try { (new D)->walk([$plain, $cell, $plain], $name, new ArrayObject([])); } catch (Hit $e) { report($e); }
}
"##,
    );
    assert_eq!(
        out,
        r##"array3 'now' ArrayObject 
array3 'late' ArrayObject 
array3 'ref' ArrayObject 
done
"##
    );
}

/// A constructor forwards one value, or a list it unpacks from a getter, to a parent whose
/// variadic is typed: every element keeps its class (Symfony's `NullableType`).
#[test]
fn test_variadic_parent_constructor() {
    let out = compile_and_run(
        r##"<?php
abstract class Type { static function null(): B { return new B("null"); } }
final class B extends Type { function __construct(public readonly string $n) {} }
class U extends Type {
    private readonly array $types;
    function __construct(Type ...$types) { $this->types = array_values($types); }
    function getTypes(): array { return $this->types; }
}
final class N extends U {
    function __construct(private readonly Type $type) {
        if ($type instanceof U) { parent::__construct(Type::null(), ...$type->getTypes()); return; }
        parent::__construct(Type::null(), $type);
    }
}
function show(U $u) { foreach ($u->getTypes() as $t) { echo $t->n, ","; } echo "\n"; }
show(new N(new B("int")));
show(new N(new U(new B("int"), new B("string"))));
$c = $argc ? "N" : "U";
show(new $c(new B("dyn")));
"##,
    );
    assert_eq!(
        out,
        r##"null,int,
null,int,string,
null,dyn,
"##
    );
}

/// `Closure` has no parent, interface or trait, whether the closure is typed, boxed or named
/// (VarDumper asks for every object it dumps).
#[test]
fn test_closure_class_relations() {
    let out = compile_and_run(
        r##"<?php
$c = function () {};
$o = $argc ? $c : new stdClass;
$n = $argc ? "Closure" : "X";
foreach ([class_parents($c), class_implements($c), class_uses($c), class_parents($o), class_implements($o), class_uses($o), class_parents($n), class_implements($n), class_uses($n), class_parents("closure")] as $r) { echo json_encode($r); }
"##,
    );
    assert_eq!(
        out,
        r##"[][][][][][][][][][]"##
    );
}

/// `$info->$method()` finds every `SplFileInfo` method, a missing file throws php's message, and
/// `getPath()`, `getPathInfo()` and an empty path answer like php (VarDumper's `SplCaster`).
#[test]
fn test_spl_file_info_computed_methods() {
    let out = compile_and_run(
        r##"<?php
class Up extends SplFileInfo { function __construct(string $p) { parent::__construct($p); } }
function t(SplFileInfo $c, string $m) {
    try { $v = $c->$m(); echo $m, " ", is_bool($v) || $v === "" ? var_export($v, true) : get_debug_type($v), "\n"; }
    catch (Throwable $e) { echo $m, " ", get_class($e), "(", $e->getCode(), "): ", $e->getMessage(), "\n"; }
}
$all = ["getPath", "getPerms", "getInode", "getSize", "getOwner", "getGroup", "getATime", "getMTime", "getCTime", "getType", "isFile", "getLinkTarget", "getRealPath", "getPathInfo"];
file_put_contents("here.txt", "x");
foreach (["here.txt", "nope/x"] as $p) { echo "== ", $p, "\n"; foreach ($all as $m) { t(new Up($p), $m); } }
foreach (["getPath", "getInode", "getType", "getPathInfo"] as $m) { t(new SplFileInfo(""), $m); }
unlink("here.txt");
foreach (["hosts", "a/b/", "/x", "a//b", "//"] as $p) { $i = new SplFileInfo($p); echo json_encode([$i->getPath(), $i->getPathname(), $i->getPathInfo()->getPathname()], JSON_UNESCAPED_SLASHES), "\n"; }
var_dump(realpath("") === getcwd(), (new SplFileInfo(""))->getRealPath() === getcwd());
"##,
    );
    assert_eq!(
        out,
        r##"== here.txt
getPath ''
getPerms int
getInode int
getSize int
getOwner int
getGroup int
getATime int
getMTime int
getCTime int
getType string
isFile true
getLinkTarget RuntimeException(0): Unable to read link here.txt, error: Invalid argument
getRealPath string
getPathInfo SplFileInfo
== nope/x
getPath string
getPerms RuntimeException(0): SplFileInfo::getPerms(): stat failed for nope/x
getInode RuntimeException(0): SplFileInfo::getInode(): stat failed for nope/x
getSize RuntimeException(0): SplFileInfo::getSize(): stat failed for nope/x
getOwner RuntimeException(0): SplFileInfo::getOwner(): stat failed for nope/x
getGroup RuntimeException(0): SplFileInfo::getGroup(): stat failed for nope/x
getATime RuntimeException(0): SplFileInfo::getATime(): stat failed for nope/x
getMTime RuntimeException(0): SplFileInfo::getMTime(): stat failed for nope/x
getCTime RuntimeException(0): SplFileInfo::getCTime(): stat failed for nope/x
getType RuntimeException(0): SplFileInfo::getType(): Lstat failed for nope/x
isFile false
getLinkTarget RuntimeException(0): Unable to read link nope/x, error: No such file or directory
getRealPath false
getPathInfo SplFileInfo
getPath ''
getInode false
getType false
getPathInfo null
["","hosts","."]
["a","a/b","a"]
["","/x","/"]
["a/","a//b","a"]
["","/","/"]
bool(true)
bool(true)
"##
    );
}

/// `ignore_user_abort()` reads and writes its directive, and a connection is never seen aborted
/// (Symfony's `BinaryFileResponse`).
#[test]
fn test_connection_state_functions() {
    let out = compile_and_run(
        r##"<?php
namespace App;
echo ini_get("ignore_user_abort"), \IGNORE_USER_ABORT(true), ini_get("ignore_user_abort"), ignore_user_abort(), ignore_user_abort(null), ignore_user_abort(false), ignore_user_abort(), "\n";
var_dump(ini_set("ignore_user_abort", "On"), ignore_user_abort(), ini_get_all()["ignore_user_abort"]);
ini_restore("ignore_user_abort");
var_dump(ini_get("ignore_user_abort"), connection_aborted(), connection_status() === CONNECTION_NORMAL, \function_exists("connection_status"));
"##,
    );
    assert_eq!(
        out,
        r##"0011110
string(1) "0"
int(1)
array(3) {
  ["global_value"]=>
  string(1) "0"
  ["local_value"]=>
  string(2) "On"
  ["access"]=>
  int(7)
}
string(1) "0"
int(0)
bool(true)
bool(true)
"##
    );
}

/// Each access to an enum evaluates only the constants php evaluates there, and each deprecated
/// constant is reported once.
#[test]
fn test_enum_case_deprecations_per_access() {
    let out = compile_and_run(
        r##"<?php set_error_handler(function (int $l, string $m): bool { echo "  ", substr($m, 0, strpos($m, " is deprecated")), "\n"; return true; });
enum E: string { case B = "b"; const K = MT_RAND_PHP; case A = DATE_RFC7231; case C = DATE_RFC7231 . "x"; }
echo "b\n"; E::B;
echo "a\n"; E::A;
echo "from\n"; E::from("b");
enum F: string { case A = DATE_RFC7231; const K = MT_RAND_PHP; case C = "c"; }
echo "fcases\n"; F::cases();
echo "ffrom\n"; F::tryFrom("zz");
enum G: string { case A = DATE_RFC7231; }
$re = new ReflectionEnumBackedCase(G::class, "A");
echo "bv\n"; $re->getBackingValue();
echo "bv2\n"; $re->getBackingValue(); G::A;
echo "end\n";

"##,
    );
    assert_eq!(
        out,
        r##"b
  Constant MT_RAND_PHP
  Constant DATE_RFC7231
  Constant DATE_RFC7231
a
from
fcases
  Constant DATE_RFC7231
ffrom
  Constant MT_RAND_PHP
bv
  Constant DATE_RFC7231
bv2
end
"##
    );
}

/// A class bound under a runtime condition or in a function body copies its parent's defaults
/// when its statement runs: already evaluated, they raise nothing again.
#[test]
fn test_conditional_classes_copy_evaluated_parent_defaults() {
    let out = compile_and_run(
        r##"<?php
set_error_handler(function (int $l, string $m): bool { echo "  ", substr($m, 0, strpos($m, " is deprecated")), "\n"; return true; });
class P { public $a = DATE_RFC7231; }
if ($argc) { class C0 extends P {} }
echo "nc0\n"; new C0;
echo "np\n"; new P;
if ($argc) { class C extends P {} }
echo "nc\n"; new C;
function f() { class C7 extends P {} } f();
echo "nc7\n"; new C7;
"##,
    );
    assert_eq!(out, r##"nc0
  Constant DATE_RFC7231
  Constant DATE_RFC7231
np
nc
nc7
"##);
}
