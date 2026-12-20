//! Purpose:
//! Checks readline arity, argument-type and implementation-name diagnostics before
//! linking.
//!
//! Called from:
//! - The compiler error integration suite.
//!
//! Key details:
//! - Requires no terminal and no executable fixture: every program is only type-checked.
//! - The callables are `mixed` and validated at run time, so a non-callable argument is
//!   not a compile error; the codegen tests cover that `TypeError`.

use super::*;

/// A call with too few or too many arguments reports the function's PHP arity.
#[test]
fn test_readline_arity_errors() {
    for (source, expected) in [
        ("<?php readline('a', 'b');", "Function 'readline' expects 0 to 1 arguments, got 2"),
        ("<?php ReadLine_Add_History();", "Function 'readline_add_history' expects 1 arguments, got 0"),
        (
            "<?php readline_callback_handler_install('> ');",
            "Function 'readline_callback_handler_install' expects 2 arguments, got 1",
        ),
        ("<?php readline_clear_history(1);", "Function 'readline_clear_history' expects 0 arguments, got 1"),
        ("<?php readline_info('a', 1, 2);", "Function 'readline_info' expects 0 to 2 arguments, got 3"),
        (
            "<?php namespace App; readline_completion_function();",
            "Function 'readline_completion_function' expects 1 arguments, got 0",
        ),
    ] {
        expect_error(source, expected);
    }
}

/// A wrong scalar or an unknown named argument compiles: php raises its `TypeError` / `Error`
/// when the call runs (asserted by `codegen::argument_errors`).
#[test]
fn test_readline_argument_errors() {
    for source in [
        "<?php readline_add_history([]);",
        "<?php readline_write_history([]);",
        "<?php readline(text: 'x');",
    ] {
        expect_no_error(source);
    }
}

/// Under `strict_types` a weak scalar compiles: php's `TypeError` is raised when the call runs.
#[test]
fn test_readline_strict_types_reject_weak_scalars() {
    for source in [
        "<?php declare(strict_types=1); readline(1);",
        "<?php declare(strict_types=1); readline_add_history(1);",
        "<?php declare(strict_types=1); readline_callback_handler_install(1, 'strlen');",
    ] {
        expect_no_error(source);
    }
}

/// A function outside the catalog stays undefined even when it shares the `readline_`
/// prefix.
#[test]
fn test_readline_unknown_function_is_undefined() {
    // php's run-time `Error: Call to undefined function readline_nope()`.
    expect_no_error("<?php readline(); readline_nope();");
}

/// Valid programs type-check: defaults, named arguments, `null` prompts, untyped
/// `readline_info()` values and every callable shape.
#[test]
fn test_readline_valid_programs_type_check() {
    for source in [
        "<?php $line = readline(); $other = readline(null); $named = readline(prompt: '> ');",
        "<?php var_dump(readline_info(), readline_info('done', 1), readline_info(var_name: 'point'));",
        "<?php readline_info('line_buffer', 12); readline_info('readline_name', ['x']);",
        "<?php readline_add_history('x'); var_dump(readline_list_history(), readline_clear_history());",
        "<?php var_dump(readline_read_history(), readline_write_history('/tmp/h'), readline_read_history(null));",
        "<?php function c(string $w, int $s, int $e): array { return []; } readline_completion_function('c');",
        "<?php readline_completion_function(fn ($w) => ['a', 'b']);",
        "<?php class H { public function line(?string $l): void {} } \
         readline_callback_handler_install('> ', [new H(), 'line']); readline_callback_read_char(); \
         readline_redisplay(); readline_on_new_line(); var_dump(readline_callback_handler_remove());",
        "<?php echo READLINE_LIB;",
    ] {
        expect_no_error(source);
    }
}
