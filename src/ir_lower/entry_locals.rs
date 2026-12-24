//! Purpose:
//! Identifies process locals whose initial storage is populated by the native entry point.
//!
//! Called from:
//! - Local assignment and increment/decrement lowering before the first write, and main body setup.
//!
//! Key details:
//! - Only main receives implicit argc/argv values; names in user functions remain ordinary locals.
//! - Declaring these slots before writes preserves initial reads and releases displaced owners.

use super::context::LoweringContext;
use crate::parser::ast::Stmt;
use crate::types::PhpType;

/// Records the entry-point owner of each process local the main body names, so reference
/// promotion of `$argc` / `$argv` keeps their values instead of treating them as unset.
pub(super) fn prepare_read_process_locals(ctx: &mut LoweringContext<'_, '_>, body: &[Stmt]) {
    if !ctx.in_main { return; }
    let read = super::local_definedness::read_variable_names(body);
    for name in ["argc", "argv"] {
        if read.contains(name) {
            prepare_process_local_for_write(ctx, name);
        }
    }
}

/// Records the entry-point owner before an assignment can treat a process local as uninitialized.
pub(super) fn prepare_process_local_for_write(ctx: &mut LoweringContext<'_, '_>, name: &str) {
    if !ctx.in_main { return; }
    let ty = match name {
        "argc" => PhpType::Int,
        "argv" => PhpType::Array(Box::new(PhpType::Str)),
        _ => return,
    };
    ctx.declare_local(name, ty);
    ctx.mark_local_initialized(name);
}
