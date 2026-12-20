//! Purpose:
//! Emits the calls that put php's `pcre.jit`, `pcre.backtrack_limit` and
//! `pcre.recursion_limit` back to the program's startup values inside the PCRE2 shim.
//!
//! Called from:
//! - `crate::codegen::frame::emit_main_prologue` (compiled `--ini pcre.*` overrides) and the web
//!   per-request resets in `crate::codegen::web` and `crate::codegen::frame`.
//!
//! Key details:
//! - The values live per thread in the shim, so every request on a worker thread must start from
//!   the startup values: the call carries them as arguments, never reading a process global.
//! - A program with no regex runtime links no shim and emits nothing.

use super::abi;
use crate::codegen_support::emit::Emitter;
use crate::ir::Module;

/// Emits `elephc_pcre2_v1_ini_reset(jit, backtrack_limit, recursion_limit)` with the compiled
/// startup values when the module uses the regex runtime.
pub(super) fn emit_reset(emitter: &mut Emitter, module: &Module) {
    if !module.required_runtime_features.regex {
        return;
    }
    let (jit, backtrack, recursion) = crate::codegen_support::startup_pcre_ini();
    emitter.comment("restore the pcre.* directives to their startup values");
    abi::emit_load_int_immediate(emitter, abi::int_arg_reg_name(emitter.target, 0), i64::from(jit));
    abi::emit_load_int_immediate(emitter, abi::int_arg_reg_name(emitter.target, 1), backtrack);
    abi::emit_load_int_immediate(emitter, abi::int_arg_reg_name(emitter.target, 2), recursion);
    emitter.bl_c("elephc_pcre2_v1_ini_reset");
}

/// Emits the reset at program start only when the program was compiled with a `pcre.*` override;
/// the shim's own defaults are php's, so a program without one needs no call.
pub(super) fn emit_startup(emitter: &mut Emitter, module: &Module) {
    if crate::codegen_support::has_pcre_ini_override() {
        emit_reset(emitter, module);
    }
}
