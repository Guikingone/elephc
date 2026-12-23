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

use crate::codegen::data_section::DataSection;
use crate::codegen_support::{abi, emit::Emitter, platform::Arch, runtime::replace_reporting_mask};
use crate::ir::Module;

/// Handler kinds and their dirty bits.
const HANDLERS: [(&str, u32); 2] = [("error", 8), ("exception", 16)];

/// Emits the snapshot-or-restore sequence inside the request-begin frame.
pub(super) fn emit(emitter: &mut Emitter, module: &Module, data: &DataSection) {
    let result = abi::int_result_reg(emitter);
    let arg0 = abi::int_arg_reg_name(emitter.target, 0);
    let restore = emitter.target.extern_symbol("elephc_web_ctx_restore");
    emitter.comment("--- application request state: snapshot at first request, restore after ---");
    abi::emit_load_symbol_to_reg(emitter, result, "_web_ctx_snapshotted", 0);
    abi::emit_branch_if_int_result_nonzero(emitter, "__rt_web_ctx_restore");
    abi::emit_store_imm_to_symbol(emitter, "_web_ctx_snapshotted", 0, 1);
    emit_eval_constants(emitter, module, 0);
    abi::emit_load_symbol_to_reg(emitter, result, "_php_error_reporting", 0);
    abi::emit_store_reg_to_symbol(emitter, result, "_web_boot_error_reporting", 0);
    abi::emit_load_int_immediate(emitter, arg0, 0x100);
    abi::emit_call_label(emitter, &restore);
    abi::emit_load_symbol_to_reg(emitter, result, "_php_default_tz_explicit", 0);
    abi::emit_store_reg_to_symbol(emitter, result, "_web_boot_tz_explicit", 0);
    // -- the boot default timezone, kept by the Rust side --
    abi::emit_call_label(emitter, "__rt_date_default_timezone_get");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("mov x0, x1");                                  // pass the timezone pointer to the saver
            emitter.instruction("mov x1, x2");                                  // pass the timezone length to the saver
        }
        Arch::X86_64 => {
            emitter.instruction("mov rdi, rax");                                // pass the timezone pointer to the saver
            emitter.instruction("mov rsi, rdx");                                // pass the timezone length to the saver
        }
    }
    let save_tz = emitter.target.extern_symbol("elephc_web_ctx_save_tz");
    abi::emit_call_label(emitter, &save_tz);
    // -- the handler stacks as bootstrap left them --
    for (kind, _) in HANDLERS {
        for part in ["stack", "value"] {
            abi::emit_load_symbol_to_reg(emitter, result, &format!("_php_{kind}_handler_{part}"), 0);
            abi::emit_store_reg_to_symbol(emitter, result, &format!("_web_boot_{kind}_{part}"), 0);
        }
    }
    abi::emit_jump(emitter, "__rt_web_ctx_done");
    emitter.label("__rt_web_ctx_restore");
    emit_eval_constants(emitter, module, 1);
    abi::emit_load_symbol_to_reg(emitter, result, "_web_boot_error_reporting", 0);
    replace_reporting_mask(emitter, result, "__rt_web_ctx_reporting_same");
    emitter.label("__rt_web_ctx_reporting_same");
    abi::emit_load_symbol_to_reg(emitter, result, "_web_ctx_dirty", 0);
    abi::emit_branch_if_int_result_zero(emitter, "__rt_web_ctx_done");
    if arg0 != result {
        emitter.instruction(&format!("mov {arg0}, {result}"));                  // pass the dirty bits as the restore argument
    }
    abi::emit_call_label(emitter, &restore);
    // -- default timezone: only when `date_default_timezone_set()` ran --
    abi::emit_load_symbol_to_reg(emitter, result, "_web_ctx_dirty", 0);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("tst x0, #4");                                  // was the default timezone changed?
            emitter.instruction("b.eq __rt_web_ctx_tz_done");                   // no: nothing to restore
        }
        Arch::X86_64 => {
            emitter.instruction("test rax, 4");                                 // was the default timezone changed?
            emitter.instruction("jz __rt_web_ctx_tz_done");                      // no: nothing to restore
        }
    }
    let boot_tz = emitter.target.extern_symbol("elephc_web_ctx_boot_tz");
    abi::emit_symbol_address(emitter, arg0, "_web_boot_tz_len");
    abi::emit_call_label(emitter, &boot_tz);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("mov x1, x0");                                  // timezone pointer into the string argument register
            abi::emit_load_symbol_to_reg(emitter, "x2", "_web_boot_tz_len", 0);
        }
        Arch::X86_64 => {
            abi::emit_load_symbol_to_reg(emitter, "rdx", "_web_boot_tz_len", 0);
        }
    }
    abi::emit_call_label(emitter, "__rt_date_default_timezone_set");
    emitter.label("__rt_web_ctx_tz_done");
    abi::emit_load_symbol_to_reg(emitter, result, "_web_boot_tz_explicit", 0);
    abi::emit_store_reg_to_symbol(emitter, result, "_php_default_tz_explicit", 0);
    // -- handler stacks: pop what the request pushed, back to the boot registration --
    for (kind, bit) in HANDLERS {
        let skip = format!("__rt_web_ctx_{kind}_handlers_done");
        let top = format!("__rt_web_ctx_{kind}_handlers_top");
        let check = format!("__rt_web_ctx_{kind}_handlers_value");
        let pop = format!("__rt_web_ctx_{kind}_handlers_pop");
        abi::emit_load_symbol_to_reg(emitter, result, "_web_ctx_dirty", 0);
        match emitter.target.arch {
            Arch::AArch64 => {
                emitter.instruction(&format!("tst x0, #{bit}"));                // did this request touch the handler stack?
                emitter.instruction(&format!("b.eq {skip}"));                   // no: nothing to restore
            }
            Arch::X86_64 => {
                emitter.instruction(&format!("test rax, {bit}"));               // did this request touch the handler stack?
                emitter.instruction(&format!("jz {skip}"));                     // no: nothing to restore
            }
        }
        emitter.label(&top);
        abi::emit_load_symbol_to_reg(emitter, result, &format!("_php_{kind}_handler_stack"), 0);
        abi::emit_branch_if_int_result_zero(emitter, &skip);
        abi::emit_cmp_reg_to_symbol(emitter, result, &format!("_web_boot_{kind}_stack"));
        abi::emit_branch_if_equal_wide(emitter, &check);
        abi::emit_jump(emitter, &pop);
        emitter.label(&check);
        abi::emit_load_symbol_to_reg(emitter, result, &format!("_php_{kind}_handler_value"), 0);
        abi::emit_cmp_reg_to_symbol(emitter, result, &format!("_web_boot_{kind}_value"));
        abi::emit_branch_if_equal_wide(emitter, &skip);
        emitter.label(&pop);
        abi::emit_call_label(emitter, &format!("__rt_core_{kind}_handler_pop"));
        abi::emit_jump(emitter, &top);
        emitter.label(&skip);
    }
    emit_define_resets(emitter, module, data);
    emitter.label("__rt_web_ctx_clear");
    abi::emit_store_imm_to_symbol(emitter, "_web_ctx_dirty", 0, 0);
    emitter.label("__rt_web_ctx_done");
}

/// Records (`restore` 0) or forgets (1) the constants interpreted code and compiled `define()`
/// published to the eval registry; programs without the eval bridge have none.
fn emit_eval_constants(emitter: &mut Emitter, module: &Module, restore: i64) {
    if !module.required_runtime_features.eval_bridge {
        return;
    }
    let argument = abi::int_arg_reg_name(emitter.target, 0);
    abi::emit_load_int_immediate(emitter, argument, restore);
    let symbol = emitter.target.extern_symbol("__elephc_eval_application_constants");
    abi::emit_call_label(emitter, &symbol);
}

/// Forgets the constants a request defined: a `define()` flag a request raised holds 2 (the
/// bootstrap's hold 1), and clearing it lets the next request test and define the name afresh.
fn emit_define_resets(emitter: &mut Emitter, module: &Module, data: &DataSection) {
    let result = abi::int_result_reg(emitter);
    let flags: Vec<(String, Option<String>, crate::types::PhpType)> = module
        .runtime_define_names
        .iter()
        .map(|name| {
            let ty = module
                .runtime_define_types
                .get(name)
                .map(|ty| ty.codegen_repr())
                .unwrap_or(crate::types::PhpType::Int);
            (crate::names::define_seen_symbol(name), Some(crate::names::ir_global_symbol(name)), ty)
        })
        .filter(|(label, _, _)| data.has_comm(label))
        .collect();
    if flags.is_empty() {
        return;
    }
    abi::emit_load_symbol_to_reg(emitter, result, "_web_ctx_dirty", 0);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("tst x0, #64");                                 // did a request define a constant?
            emitter.instruction("b.eq __rt_web_ctx_defines_done");              // no: every flag is the bootstrap's
        }
        Arch::X86_64 => {
            emitter.instruction("test rax, 64");                                // did a request define a constant?
            emitter.instruction("jz __rt_web_ctx_defines_done");                // no: every flag is the bootstrap's
        }
    }
    for (index, (label, slot, ty)) in flags.iter().enumerate() {
        let next = format!("__rt_web_ctx_define_{index}");
        abi::emit_load_symbol_to_reg(emitter, result, label, 0);
        match emitter.target.arch {
            Arch::AArch64 => {
                emitter.instruction("cmp x0, #2");                              // was the constant defined while serving a request?
                emitter.instruction(&format!("b.ne {next}"));                   // no: undefined or defined by the bootstrap
            }
            Arch::X86_64 => {
                emitter.instruction("cmp rax, 2");                              // was the constant defined while serving a request?
                emitter.instruction(&format!("jne {next}"));                    // no: undefined or defined by the bootstrap
            }
        }
        abi::emit_store_zero_to_symbol(emitter, label, 0);
        if let Some(slot) = slot {
            emit_release_define_slot(emitter, slot, ty);
        }
        emitter.label(&next);
    }
    emitter.label("__rt_web_ctx_defines_done");
}

/// Releases the value a request's `define()` left in the constant's slot, which the define owns
/// (a persisted string, a retained array or object, a boxed Mixed). The slot is emptied before
/// the release, as the process epilogue does, so a destructor that reads the constant sees none.
fn emit_release_define_slot(emitter: &mut Emitter, slot: &str, ty: &crate::types::PhpType) {
    use crate::types::PhpType;
    match ty {
        PhpType::Str => {
            abi::emit_load_symbol_to_reg(emitter, abi::int_result_reg(emitter), slot, 0);
            abi::emit_store_zero_to_symbol(emitter, slot, 0);
            abi::emit_store_zero_to_symbol(emitter, slot, 8);
            abi::emit_call_label(emitter, "__rt_heap_free_safe");
        }
        other if other.is_refcounted() => {
            abi::emit_load_symbol_to_result(emitter, slot, other);
            abi::emit_store_zero_to_symbol(emitter, slot, 0);
            abi::emit_decref_if_refcounted(emitter, other);
        }
        _ => {}
    }
}
