//! Purpose:
//! Regression tests for runtime-name fetches inside a closure whose scope is bound at run time:
//! each scope split arm takes its scope's shared helper and resolves private names as that scope.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected output was produced by php 8.5 on the same source.

use crate::support::*;

/// `$this->{$name} ??= $v` and `??` in a rebound closure reach the private slot of the bound scope.
#[test]
fn test_rebound_closure_runtime_name_fetches_follow_the_bound_scope() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
class Base { private $d = 'base'; protected $p = 'base-p'; private $n; public $pub = 'pub'; }
class Child extends Base { private $d = 'child'; protected $q; }
class Other { private $d = 'other'; public $z; }
class Ask {
    private $answer;
    protected $hint = 'h';
    public static function resolver(): Closure {
        $self = new self;
        return function (string $name, $value) {
            $this->{$name} ??= $value;
            echo get_class($this), ' ', $name, '=', $this->{$name}, "\n";
            echo $this->{$name} ?? 'unset', "\n";
        };
    }
}
$resolve = Ask::resolver();
$suffix = $argc > 0 ? '' : 'x';
foreach ([['Base', 'Base', 'd'], ['Child', 'Child', 'd'], ['Child', 'Child', 'p'],
          ['Child', 'Child', 'q'], ['Base', 'Base', 'n'], ['Other', 'Other', 'd'], ['Other', 'Other', 'z'],
          ['Ask', 'Ask', 'answer'], ['Ask', 'Ask', 'hint'], ['Child', 'Base', 'pub'], ['Child', 'Base', 'd']] as [$class, $scope, $name]) {
    $bound = Closure::bind($resolve, new $class(), $scope);
    try { $bound($name . $suffix, 'set'); } catch (Error $e) { echo $e->getMessage(), "\n"; }
}
$read = function (string $name) { return $this->{$name} ?? 'none'; };
foreach ([['Base', 'Base'], ['Child', 'Child']] as [$class, $scope]) {
    foreach (['d', 'p', 'n', 'pub', 'missing'] as $name) {
        try {
            echo "$class/$scope $name ", Closure::bind($read, new $class(), $scope)($name . $suffix), "\n";
        } catch (Error $e) {
            echo "$class/$scope $name ", $e->getMessage(), "\n";
        }
    }
}
"#,
    );
    assert!(out.success, "stdout={:?}\nstderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "Base d=base\nbase\nChild d=child\nchild\nChild p=base-p\nbase-p\nChild q=set\nset\nBase n=set\nset\nOther d=other\nother\nOther z=set\nset\nAsk answer=set\nset\nAsk hint=h\nh\nChild pub=pub\npub\nChild d=base\nbase\nBase/Base d base\nBase/Base p base-p\nBase/Base n none\nBase/Base pub pub\nBase/Base missing none\nChild/Child d child\nChild/Child p base-p\nChild/Child n none\nChild/Child pub pub\nChild/Child missing none\n", "{}", out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
