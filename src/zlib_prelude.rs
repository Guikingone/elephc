//! Purpose:
//! PHP's incremental zlib surface: `inflate_init()`, `inflate_add()`, `deflate_init()`,
//! `deflate_add()`, `inflate_get_status()`, `inflate_get_read_len()` and the
//! `InflateContext` / `DeflateContext` classes, over the `elephc_zlib` bridge.
//!
//! Called from:
//! - `crate::pipeline::compile()` and the codegen test harness via `inject_if_used`,
//!   before name resolution.
//! - `crate::autoload::prelude_probe`, through `program_uses_surface`.
//!
//! Key details:
//! - Declaring the `extern "elephc_zlib"` block is what links the bridge and zlib, so a
//!   program without these functions links neither.
//! - The one-shot `gzinflate()` family stays with the registry builtins.
//! - The declarations are built as AST; no PHP text is parsed.

mod build;

use elephc_builtin_contract::{contracts, BuiltinRequirement};

use crate::parser::ast::{Program, Stmt};

/// The classes of this surface.
const CLASSES: &[&str] = &["InflateContext", "DeflateContext"];

/// Builds the declarations of the surface.
pub(crate) fn zlib_declarations() -> Program {
    build::zlib_declarations()
}

/// Returns the public function names of the surface, from the shared catalog.
fn function_names() -> impl Iterator<Item = &'static str> {
    contracts()
        .iter()
        .filter(|contract| contract.requirements.contains(&BuiltinRequirement::Bridge("elephc_zlib")))
        .map(|contract| contract.name)
}

/// Whether `name`, a possibly qualified raw source name, ends in one of `candidates`.
fn names_one_of(name: &str, mut candidates: impl Iterator<Item = &'static str>) -> bool {
    let segment = name.rsplit('\\').next().unwrap_or(name);
    candidates.any(|candidate| segment.eq_ignore_ascii_case(candidate))
}

/// Whether `program` uses this surface; the same test `inject_if_used` applies.
///
/// Also run by `crate::autoload::prelude_probe` over the autoload closure. A name counts
/// whether it is called, passed as a callable string or probed with `function_exists()`.
pub fn program_uses_surface(program: &[Stmt]) -> bool {
    let usage = crate::prelude_prune::usage::collect(program);
    usage
        .functions
        .iter()
        .chain(&usage.literals)
        .chain(&usage.callable_slot_literals)
        .any(|name| names_one_of(name, function_names()))
        || usage
            .classes
            .iter()
            .chain(&usage.literals)
            .any(|name| names_one_of(name, CLASSES.iter().copied()))
}

/// Injects the zlib prelude when the program references its surface, or when `force`
/// (`--with-zlib`) asks for it; every other program is returned untouched.
pub fn inject_if_used(
    program: Program,
    force: bool,
    inventory: &mut crate::optimize::reachability::PreludeInventory,
) -> Program {
    crate::compiler_stack::with_compiler_stack(|| {
        if !force && !program_uses_surface(&program) {
            return program;
        }
        let mut declarations = zlib_declarations();
        inventory.record_program("zlib", &declarations);
        declarations.extend(program);
        declarations
    })
}

#[cfg(test)]
mod tests {
    //! Purpose:
    //! Detection tests of the zlib prelude and its agreement with the shared catalog.
    //!
    //! Called from:
    //! - `cargo test` through Rust's test harness.

    use super::*;
    use crate::parser::ast::StmtKind;

    /// Parses `source` and reports whether it uses the surface.
    fn uses(source: &str) -> bool {
        let tokens = crate::lexer::tokenize(source).expect("tokenizes");
        program_uses_surface(&crate::parser::parse(&tokens).expect("parses"))
    }

    /// Every way of naming the surface is seen; the one-shot functions are not part of it.
    #[test]
    fn detects_the_surface() {
        for source in [
            "<?php $c = inflate_init(31);",
            "<?php namespace App; $c = Inflate_Init(31);",
            "<?php $f = 'deflate_add';",
            "<?php if (function_exists('inflate_get_status')) { echo 1; }",
            "<?php function f(?\\InflateContext $c): void {}",
            "<?php var_dump($argc instanceof DeflateContext);",
        ] {
            assert!(uses(source), "{source}");
        }
        assert!(!uses("<?php echo gzinflate(gzdeflate('a')); my_inflate_init();"));
    }

    /// The declared public functions are exactly the catalogued ones.
    #[test]
    fn declares_the_catalogued_functions() {
        let mut declared: Vec<String> = zlib_declarations()
            .into_iter()
            .filter_map(|stmt| match stmt.kind {
                StmtKind::FunctionDecl { name, .. } if !name.starts_with("__elephc_") => Some(name),
                _ => None,
            })
            .collect();
        declared.sort_unstable();
        let mut catalogued: Vec<&str> = function_names().collect();
        catalogued.sort_unstable();
        assert_eq!(declared, catalogued);
        assert_eq!(declared.len(), 6);
    }
}
