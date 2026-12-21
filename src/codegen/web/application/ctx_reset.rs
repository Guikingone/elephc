//! Purpose:
//! Emits the per-request restore of engine state an application worker must not leak between
//! requests: `error_reporting` plus the process-level items (`chdir`, `umask`) kept in Rust.
//!
//! Called from:
//! - `elephc_web_application_request_begin` in `super`.
//!
//! Key details:
//! - The first call snapshots the boot values (nothing has run between the bootstrap commit and
//!   the first request), later calls restore them.
//! - Setters raise bits in `_web_ctx_dirty` with one store; an unchanged request costs one load
//!   and one branch for the dirty word and one compare for `error_reporting`.

use crate::codegen_support::{abi, emit::Emitter, runtime::replace_reporting_mask};

/// Emits the snapshot-or-restore sequence inside the request-begin frame.
pub(super) fn emit(emitter: &mut Emitter) {
    let result = abi::int_result_reg(emitter);
    let arg0 = abi::int_arg_reg_name(emitter.target, 0);
    let restore = emitter.target.extern_symbol("elephc_web_ctx_restore");
    emitter.comment("--- application request state: snapshot at first request, restore after ---");
    abi::emit_load_symbol_to_reg(emitter, result, "_web_ctx_snapshotted", 0);
    abi::emit_branch_if_int_result_nonzero(emitter, "__rt_web_ctx_restore");
    abi::emit_store_imm_to_symbol(emitter, "_web_ctx_snapshotted", 0, 1);
    abi::emit_load_symbol_to_reg(emitter, result, "_php_error_reporting", 0);
    abi::emit_store_reg_to_symbol(emitter, result, "_web_boot_error_reporting", 0);
    abi::emit_load_int_immediate(emitter, arg0, 0x100);
    abi::emit_call_label(emitter, &restore);
    abi::emit_jump(emitter, "__rt_web_ctx_done");
    emitter.label("__rt_web_ctx_restore");
    abi::emit_load_symbol_to_reg(emitter, result, "_web_boot_error_reporting", 0);
    replace_reporting_mask(emitter, result, "__rt_web_ctx_reporting_same");
    emitter.label("__rt_web_ctx_reporting_same");
    abi::emit_load_symbol_to_reg(emitter, result, "_web_ctx_dirty", 0);
    abi::emit_branch_if_int_result_zero(emitter, "__rt_web_ctx_done");
    if arg0 != result {
        emitter.instruction(&format!("mov {arg0}, {result}"));                  // pass the dirty bits as the restore argument
    }
    abi::emit_store_imm_to_symbol(emitter, "_web_ctx_dirty", 0, 0);
    abi::emit_call_label(emitter, &restore);
    emitter.label("__rt_web_ctx_done");
}
