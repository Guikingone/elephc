//! Purpose:
//! Gives a program that calls `phpinfo()` the functions that print it, with the values the
//! program has when the call runs.
//!
//! Called from:
//! - `crate::pipeline::compile`, once the autoloaded files and the late preludes are in.
//! - The codegen test harness, at the same point.
//!
//! Key details:
//! - `crate::builtins::system::phpinfo` lowers the call to [`ENTRY`]; Magician calls the same one.
//! - The page reads the configuration through `ini_get_all()`, so its prelude is completed here.
//! - Only the extensions of the binary are listed.

mod build;
mod tables;

use crate::opcache_prelude::detect::{program_declares, program_references};
use crate::opcache_prelude::inject_cli_ini_if_used;
use crate::optimize::reachability::PreludeInventory;
use crate::parser::ast::Program;
use crate::php_version::PhpVersion;

/// The function a `phpinfo()` call runs.
pub(crate) const ENTRY: &str = "__elephc_phpinfo";

/// Prepends the declarations when `program` names `phpinfo`, or holds an `eval()` whose code may
/// name it in a build with the interpreter, and does not have them yet.
pub fn inject_if_used(
    program: Program,
    target: &str,
    php_version: PhpVersion,
    overrides: &[(String, String)],
    web: bool,
    inventory: &mut PreludeInventory,
) -> Program {
    let interpreted = !crate::no_interpreter::is_enabled() && program_references(&program, "eval");
    if !(interpreted || program_references(&program, "phpinfo")) || program_declares(&program, ENTRY) {
        return program;
    }
    let curl = program_declares(&program, "curl_version");
    let php = php_version.reported_version_string();
    let mut combined = crate::synthetic_class::php_semantics_declarations(|| {
        build::declarations(
            web,
            curl,
            &tables::html_open(&php),
            php_version.zend_version(),
            &tables::general(target, web, php_version),
            &tables::modules(&php, target),
        )
    });
    inventory.record_program("phpinfo", &combined);
    combined.extend(program);
    inject_cli_ini_if_used(combined, php_version, overrides, web, inventory)
}
