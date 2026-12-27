//! Purpose:
//! Checks the argument type checks of runtime callable calls and `new $class(...)` on every
//! target: the declared type is judged before the callee runs.
//!
//! Called from:
//! - The all-target AST-to-EIR regression suite.
//!
//! Key details:
//! - The php-visible results are pinned by the `php_parity` fixtures; these cases keep the emitted
//!   checks present on the targets those fixtures do not run on.

/// Lowers and emits `source` for `target`.
fn assembly(source: &str, target: &str) -> String {
    let module = super::lower_source_at_for_target(
        source, std::path::Path::new("main.php"), std::path::Path::new("."),
        crate::codegen::platform::Target::parse(target).unwrap(),
    );
    crate::codegen::generate_user_asm_from_ir(&module, false, false).unwrap()
}

/// Regular, positional variadic and named variadic arguments each reach a refusal.
fn verify_callable_arguments_are_judged(target: &str) {
    let source = |types: &str| format!(r#"<?php
interface Shape {{}}
function call(callable $c, ...$v): mixed {{ return $c(...$v); }}
$f = function({types}): int {{ return 1; }};
echo call($f, $argc, ...['name' => $argc]);
"#);
    let guards = |types: &str| {
        let asm = assembly(&source(types), target);
        (asm.matches("type_guard_refused").count(), asm.matches("_eir_variadic_refusal_prefix").count())
    };
    // Other callables of the program (builtin wrappers, preludes) carry their own checks.
    let (untyped, untyped_prefixes) = guards("mixed $a, mixed ...$r");
    let (regular, _) = guards("Shape $a, mixed ...$r");
    let (collected, prefixes) = guards("mixed $a, int ...$r");
    assert!(regular > untyped, "{target}: a class-typed parameter is judged");
    assert!(collected >= untyped + 2, "{target}: positional and named extras are both judged: {untyped} -> {collected}");
    assert!(prefixes > untyped_prefixes, "{target}: a collected argument is refused by position");
}

/// A closure declared in a class carries the name php gives it in argument errors.
fn verify_closure_diagnostic_name(target: &str) {
    let asm = assembly(r#"<?php
class Owner { function make(): Closure { return fn(int $x): int => $x; } }
function call(callable $c, mixed $v): mixed { return $c($v); }
echo call((new Owner)->make(), $argc);
"#, target);
    assert!(asm.contains("Owner::{closure:Owner::make():2}"), "{target}: qualified closure name");
}

supported_target_cases!(callable_arguments_are_judged, verify_callable_arguments_are_judged);
supported_target_cases!(closure_diagnostic_name, verify_closure_diagnostic_name);
