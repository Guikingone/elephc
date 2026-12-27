//! Purpose:
//! Routes ordinary runtime warning lines through PHP error handlers and reporting masks.
//!
//! Called from:
//! - Existing runtime warning producers through __rt_diag_warning.
//!
//! Key details:
//! - Fragments are joined before dispatch, and detached before a reentrant warning.
//! - Producers explicitly finish a diagnostic; newlines inside data never delimit it.
//! - Volatile registers are preserved because legacy producers used a leaf writer.
//! - Every completed diagnostic publishes cleanup before native or host callbacks can throw.

use crate::codegen_support::{abi, emit::Emitter, platform::Arch,
    emit_box_current_owned_value_as_mixed, emit_box_current_value_as_mixed};
use crate::types::PhpType;

/// Set after a direct mask change until an INI write provides a new raw spelling.
pub(crate) const REPORTING_TEXT_INVALIDATED: &str = "__elephc_ini_reporting_changed";

/// A write of the current severity mask preserves PHP's configured INI spelling.
pub(crate) fn replace_reporting_mask(emitter: &mut Emitter, register: &str, unchanged: &str) {
    abi::emit_cmp_reg_to_symbol(emitter, register, "_php_error_reporting");
    abi::emit_branch_if_equal_wide(emitter, unchanged);
    abi::emit_store_reg_to_symbol(emitter, register, "_php_error_reporting", 0);
    let flag = emitter.target.extern_symbol(REPORTING_TEXT_INVALIDATED);
    let scratch = match emitter.target.arch {
        Arch::AArch64 => "x12",
        Arch::X86_64 => "r11",
    };
    abi::emit_load_int_immediate(emitter, scratch, 1);
    abi::emit_store_reg_to_symbol(emitter, scratch, &flag, 0);
}

/// The levels `@` leaves in `error_reporting()`: `E_ERROR | E_PARSE | E_CORE_ERROR |
/// E_COMPILE_ERROR | E_USER_ERROR | E_RECOVERABLE_ERROR`.
const SILENCED_REPORTING_MASK: i64 = 4437;

/// Narrows a reporting mask read into `register` while an `@` expression is running, as php
/// lowers the mask itself for that time: a user error handler tells a silenced diagnostic by it.
/// `label` must be unique in the emitted object.
pub(crate) fn emit_silenced_reporting_mask(emitter: &mut Emitter, register: &str, label: &str) {
    let scratch = match emitter.target.arch {
        Arch::AArch64 => "x12",
        Arch::X86_64 => "r11",
    };
    abi::emit_load_symbol_to_reg(emitter, scratch, "_rt_diag_suppression", 0);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction(&format!("cbz {scratch}, {label}"));            // outside `@` the mask is read as it is
            abi::emit_load_int_immediate(emitter, scratch, SILENCED_REPORTING_MASK);
            emitter.instruction(&format!("and {register}, {register}, {scratch}")); // keep only the levels `@` cannot silence
        }
        Arch::X86_64 => {
            emitter.instruction(&format!("test {scratch}, {scratch}"));         // is an `@` expression running?
            emitter.instruction(&format!("jz {label}"));                        // outside `@` the mask is read as it is
            emitter.instruction(&format!("and {register}, {SILENCED_REPORTING_MASK}")); // keep only the levels `@` cannot silence
        }
    }
    emitter.label(label);
}

const FRAME: usize = 1024;
const BUFFER: usize = 704;
const LENGTH: usize = 712;
const LEVEL: usize = 720;
const PREFIX: usize = 728;
const ARRAY: usize = 736;
const ARGS: usize = 744;
const RESULT: usize = 752;
const HANDLED: usize = 760;
const COMPLETE: usize = 768;
const ACTIVATION: usize = 800;

/// Selects one instruction while keeping all control-flow and ownership steps shared.
fn ins(e: &mut Emitter, arm: &str, x86: &str) {
    e.instruction(if e.target.arch == Arch::AArch64 { arm } else { x86 });      // emit the matching target instruction for this shared warning step
}

/// Loads one local scratch word into a C argument register.
pub(crate) fn arg(e: &mut Emitter, index: usize, offset: usize) {
    abi::emit_load_temporary_stack_slot(e, abi::int_arg_reg_name(e.target, index), offset);
}

/// Stores the current integer result in the warning frame.
fn save(e: &mut Emitter, offset: usize) {
    abi::emit_store_to_sp(e, abi::int_result_reg(e), offset);
}

/// Preserves or restores every volatile general/SIMD register used by legacy warning producers.
pub(crate) fn volatile_registers(e: &mut Emitter, restore: bool) {
    let arm = e.target.arch == Arch::AArch64;
    let registers = if arm {
        (0..19).map(|index| format!("x{index}")).collect::<Vec<_>>()
    } else {
        ["rax", "rcx", "rdx", "rsi", "rdi", "r8", "r9", "r10", "r11"].into_iter().map(str::to_string).collect()
    };
    for (index, register) in registers.iter().enumerate() {
        if restore { abi::emit_load_temporary_stack_slot(e, register, index * 8); }
        else { abi::emit_store_to_sp(e, register, index * 8); }
    }
    for index in 0..if arm { 32 } else { 16 } {
        let offset = 160 + index * 16;
        let instruction = if arm {
            format!("{} q{index}, [sp, #{offset}]", if restore { "ldr" } else { "str" })
        } else if restore {
            format!("movdqu xmm{index}, XMMWORD PTR [rsp + {offset}]")
        } else {
            format!("movdqu XMMWORD PTR [rsp + {offset}], xmm{index}")
        };
        e.instruction(&instruction);                                            // preserve the complete SIMD value across user callbacks and libc calls
    }
}

/// Saves producer registers before publishing whether this call finishes the diagnostic.
fn emit_entry(e: &mut Emitter, complete: bool) {
    e.label_global(if complete { "__rt_diag_warning" } else { "__rt_diag_warning_fragment" });
    if e.target.arch == Arch::AArch64 {
        // A generic large-frame prologue borrows x9 for its distant footer.
        // Preserve every producer register by using directly addressable single stores.
        e.instruction("sub sp, sp, #1024");                                     // reserve the complete warning frame without scratch registers
        e.instruction("str x29, [sp, #1008]");                                  // preserve caller linkage without borrowing a volatile register
        e.instruction("str x30, [sp, #1016]");                                  // preserve the return address at the fixed frame footer
        e.instruction("add x29, sp, #1008");                                    // establish the standard frame pointer for unwind cleanup
    } else {
        abi::emit_frame_prologue(e, FRAME);
    }
    volatile_registers(e, false);
    abi::emit_load_int_immediate(e, abi::int_result_reg(e), i64::from(complete));
    save(e, COMPLETE);
    abi::emit_jump(e, "__rt_warning_append");
}

/// Joins explicit fragments and dispatches each completed diagnostic exactly once.
/// Emits `__rt_diag_resolve_site`: copies the published `_php_site` record into
/// `_php_diagnostic_file`, `_php_diagnostic_file_len` and `_php_diagnostic_line`.
///
/// A call or raise site publishes one pointer to a static `{file descriptor, line}` record (see
/// `prepare_call_site`); the descriptor is `{ptr, len}` and zero names the entry file. The
/// initial `_php_site_none` record keeps the old "no published location" answer (length zero).
/// Every register it touches is restored, so callers need not spill anything.
fn emit_diag_resolve_site(e: &mut Emitter) {
    e.label_global("__rt_diag_resolve_site");
    if e.target.arch == Arch::AArch64 {
        e.instruction("stp x9, x10, [sp, #-32]!");                              // preserve the scratch registers this helper uses
        e.instruction("stp x11, x12, [sp, #16]");                               // preserve the record and payload registers
        let site = abi::php_site_symbol(&e.target);
        abi::emit_load_symbol_to_reg(e, "x11", &site, 0);
        e.instruction("ldr x12, [x11, #8]");                                    // the site's line
        abi::emit_store_reg_to_symbol(e, "x12", "_php_diagnostic_line", 0);
        abi::emit_symbol_address(e, "x10", "_php_site_none");
        e.instruction("cmp x11, x10");                                          // no site published yet?
        e.instruction("b.eq __rt_diag_resolve_site_none");                      // keep the bare-line answer
        e.instruction("ldr x12, [x11]");                                        // the site's file descriptor
        e.instruction("cbz x12, __rt_diag_resolve_site_entry");                 // zero names the entry file
        e.instruction("ldr x10, [x12]");                                        // descriptor pointer
        e.instruction("ldr x12, [x12, #8]");                                    // descriptor length
        e.instruction("b __rt_diag_resolve_site_store");                        // publish both words
        e.label("__rt_diag_resolve_site_entry");
        abi::emit_symbol_address(e, "x10", "_script_source_file");
        abi::emit_load_symbol_to_reg(e, "x12", "_script_source_file_len", 0);
        e.instruction("b __rt_diag_resolve_site_store");                        // publish the entry file
        e.label("__rt_diag_resolve_site_none");
        e.instruction("mov x10, #0");                                           // no file
        e.instruction("mov x12, #0");                                           // and no length
        e.label("__rt_diag_resolve_site_store");
        abi::emit_store_reg_to_symbol(e, "x10", "_php_diagnostic_file", 0);
        abi::emit_store_reg_to_symbol(e, "x12", "_php_diagnostic_file_len", 0);
        e.instruction("ldp x11, x12, [sp, #16]");                               // restore the record and payload registers
        e.instruction("ldp x9, x10, [sp], #32");                                // restore the scratch registers
        e.instruction("ret");                                                   // location published
    } else {
        e.instruction("push r9");                                               // preserve the payload register
        e.instruction("push r10");                                              // preserve the file register
        e.instruction("push r11");                                              // preserve the record register
        let site = abi::php_site_symbol(&e.target);
        abi::emit_load_symbol_to_reg(e, "r11", &site, 0);
        e.instruction("mov r9, QWORD PTR [r11 + 8]");                           // the site's line
        abi::emit_store_reg_to_symbol(e, "r9", "_php_diagnostic_line", 0);
        abi::emit_symbol_address(e, "r10", "_php_site_none");
        e.instruction("cmp r11, r10");                                          // no site published yet?
        e.instruction("je __rt_diag_resolve_site_none");                        // keep the bare-line answer
        e.instruction("mov r9, QWORD PTR [r11]");                               // the site's file descriptor
        e.instruction("test r9, r9");                                           // zero names the entry file
        e.instruction("jz __rt_diag_resolve_site_entry");                       // use the entry script
        e.instruction("mov r10, QWORD PTR [r9]");                               // descriptor pointer
        e.instruction("mov r9, QWORD PTR [r9 + 8]");                            // descriptor length
        e.instruction("jmp __rt_diag_resolve_site_store");                      // publish both words
        e.label("__rt_diag_resolve_site_entry");
        abi::emit_symbol_address(e, "r10", "_script_source_file");
        abi::emit_load_symbol_to_reg(e, "r9", "_script_source_file_len", 0);
        e.instruction("jmp __rt_diag_resolve_site_store");                      // publish the entry file
        e.label("__rt_diag_resolve_site_none");
        e.instruction("xor r10, r10");                                          // no file
        e.instruction("xor r9, r9");                                            // and no length
        e.label("__rt_diag_resolve_site_store");
        abi::emit_store_reg_to_symbol(e, "r10", "_php_diagnostic_file", 0);
        abi::emit_store_reg_to_symbol(e, "r9", "_php_diagnostic_file_len", 0);
        e.instruction("pop r11");                                               // restore the record register
        e.instruction("pop r10");                                               // restore the file register
        e.instruction("pop r9");                                                // restore the payload register
        e.instruction("ret");                                                   // location published
    }
}

pub(super) fn emit_warning_dispatch(e: &mut Emitter) {
    emit_diag_resolve_site(e);
    let arm = e.target.arch == Arch::AArch64;
    let result = abi::int_result_reg(e);
    let a0 = abi::int_arg_reg_name(e.target, 0);
    let a1 = abi::int_arg_reg_name(e.target, 1);
    let scratch = if arm { "x10" } else { "r10" };
    let input_ptr = if arm { 8 } else { 32 };
    let input_len = if arm { 16 } else { 24 };
    emit_entry(e, false);
    emit_entry(e, true);
    // Both entries arrive with the same live frame. Keep this continuation in
    // the full-warning atom so ABI analysis starts at its actual prologue.
    // The fragment entry crosses atoms through an unconditional jump only.
    e.label_shared("__rt_warning_append");
    // Materialize the raise site's location from the published `_php_site` record into the
    // `_php_diagnostic_*` words the rest of the dispatch reads.
    abi::emit_call_label(e, "__rt_diag_resolve_site");
    arg(e, 0, input_len);
    abi::emit_reg_move(e, result, a0);
    abi::emit_branch_if_int_result_zero(e, "__rt_warning_done");
    abi::emit_load_symbol_to_reg(e, scratch, "_rt_diag_pending_len", 0);
    abi::emit_store_to_sp(e, scratch, PREFIX);
    arg(e, 1, input_len);
    ins(e, "adds x1, x1, x10", "add rsi, r10");
    ins(e, "b.hs __rt_warning_allocation_failed", "jc __rt_warning_allocation_failed");
    abi::emit_store_to_sp(e, a1, LENGTH);
    abi::emit_load_symbol_to_reg(e, a0, "_rt_diag_pending_ptr", 0);
    abi::emit_call_label(e, &e.target.extern_symbol("realloc"));
    abi::emit_branch_if_int_result_zero(e, "__rt_warning_allocation_failed");
    save(e, BUFFER);
    abi::emit_reg_move(e, a0, result);
    abi::emit_load_temporary_stack_slot(e, scratch, PREFIX);
    ins(e, "add x0, x0, x10", "add rdi, r10");
    arg(e, 1, input_ptr);
    arg(e, 2, input_len);
    abi::emit_call_label(e, &e.target.extern_symbol("memcpy"));
    arg(e, 0, BUFFER);
    arg(e, 1, LENGTH);
    abi::emit_store_reg_to_symbol(e, a0, "_rt_diag_pending_ptr", 0);
    abi::emit_store_reg_to_symbol(e, a1, "_rt_diag_pending_len", 0);
    abi::emit_load_temporary_stack_slot(e, result, COMPLETE);
    abi::emit_branch_if_int_result_zero(e, "__rt_warning_done");
    abi::emit_store_zero_to_symbol(e, "_rt_diag_pending_ptr", 0);
    abi::emit_store_zero_to_symbol(e, "_rt_diag_pending_len", 0);
    for offset in [ARGS, RESULT, HANDLED, PREFIX] {
        abi::emit_load_int_immediate(e, result, 0);
        save(e, offset);
    }
    emit_activation(e);
    abi::emit_load_int_immediate(e, result, 2);
    save(e, LEVEL);
    // Match complete prefixes before stripping them from the handler's message.
    for (symbol, level, prefix, next) in [
        ("_rt_warning_prefix", 2, 9, "__rt_warning_notice"),
        ("_rt_notice_prefix", 8, 8, "__rt_warning_deprecated"),
        ("_rt_deprecated_prefix", 8192, 12, "__rt_warning_category_ready"),
    ] {
        abi::emit_load_temporary_stack_slot(e, result, LENGTH);
        ins(e, &format!("cmp x0, #{prefix}"), &format!("cmp rax, {prefix}"));
        ins(e, &format!("b.lo {next}"), &format!("jb {next}"));
        arg(e, 0, BUFFER);
        abi::emit_symbol_address(e, a1, symbol);
        abi::emit_load_int_immediate(e, abi::int_arg_reg_name(e.target, 2), prefix);
        abi::emit_call_label(e, &e.target.extern_symbol("memcmp"));
        ins(e, "cmp x0, #0", "test eax, eax");
        ins(e, &format!("b.ne {next}"), &format!("jne {next}"));
        abi::emit_load_int_immediate(e, result, level);
        save(e, LEVEL);
        abi::emit_load_int_immediate(e, result, prefix);
        save(e, PREFIX);
        abi::emit_jump(e, "__rt_warning_category_ready");
        e.label(next);
    }
    // php escapes an internal function's text once, before any reader sees it.
    if !e.phpext_output {
        arg(e, 0, BUFFER);
        arg(e, 1, LENGTH);
        arg(e, 2, PREFIX);
        abi::emit_call_label(e, "__rt_diag_escape_html");
        save(e, BUFFER);
        abi::emit_store_to_sp(e, if arm { "x1" } else { "rdx" }, LENGTH);
    }
    abi::emit_load_symbol_to_reg(e, result, "_php_error_handler_callable", 0);
    abi::emit_branch_if_int_result_zero(e, "__rt_warning_default");
    abi::emit_load_symbol_to_reg(e, result, "_php_error_handler_mask", 0);
    abi::emit_load_temporary_stack_slot(e, scratch, LEVEL);
    ins(e, "and x0, x0, x10", "and rax, r10");
    abi::emit_branch_if_int_result_zero(e, "__rt_warning_default");
    emit_arguments(e);
    abi::emit_load_symbol_to_reg(e, a0, "_php_error_handler_callable", 0);
    arg(e, 1, ARGS);
    abi::emit_call_label(e, "__rt_error_handler_invoke");
    save(e, RESULT);
    // Only the exact PHP boolean false selects the default warning path.
    ins(e, "ldr x10, [x0]", "mov r10, QWORD PTR [rax]");
    ins(e, "cmp x10, #3", "cmp r10, 3");
    ins(e, "b.ne __rt_warning_handled", "jne __rt_warning_handled");
    ins(e, "ldr x10, [x0, #8]", "mov r10, QWORD PTR [rax + 8]");
    ins(e, "cbz x10, __rt_warning_default", "test r10, r10");
    if !arm {
        e.instruction("jz __rt_warning_default");                              // boolean false selects default output with its cleanup still published
    }
    e.label("__rt_warning_handled");
    abi::emit_load_int_immediate(e, result, 1);
    save(e, HANDLED);
    e.label("__rt_warning_default");
    abi::emit_load_temporary_stack_slot(e, result, HANDLED);
    abi::emit_branch_if_int_result_nonzero(e, "__rt_warning_release");
    // php's internal handler records BEFORE it consults the reporting mask, so a diagnostic
    // `@` or `error_reporting(0)` silences is still what `error_get_last()` answers.
    emit_record_last_error(e);
    abi::emit_load_symbol_to_reg(e, result, "_php_error_reporting", 0);
    abi::emit_load_temporary_stack_slot(e, scratch, LEVEL);
    ins(e, "and x0, x0, x10", "and rax, r10");
    abi::emit_branch_if_int_result_zero(e, "__rt_warning_release");
    if e.phpext_output {
        // Under `--emit phpext`, `__rt_diag_write` forwards each write to the host
        // PHP error handler. The host adds the newline and source location itself,
        // exactly as for an internal PHP diagnostic, so send only the raw message.
        if arm {
            arg(e, 1, BUFFER);
            arg(e, 2, LENGTH);
        } else {
            arg(e, 0, BUFFER);
            arg(e, 1, LENGTH);
        }
        abi::emit_call_label(e, "__rt_diag_write");
    } else {
        emit_located_display(e);
    }
    e.label("__rt_warning_release");
    abi::emit_store_zero_to_symbol(e, "_rt_diag_warning_message_len", 0);
    abi::emit_load_temporary_stack_slot(e, scratch, ACTIVATION);
    abi::emit_store_reg_to_symbol(e, scratch, "_exc_call_frame_top", 0);
    abi::emit_temporary_stack_address(e, a0, 0);
    abi::emit_call_label(e, "__rt_warning_cleanup");
    e.label("__rt_warning_done");
    volatile_registers(e, true);
    if arm {
        e.instruction("ldr x30, [sp, #1016]");                                  // restore linkage without clobbering the producer's saved x9
        e.instruction("ldr x29, [sp, #1008]");                                  // reload the caller frame pointer from the fixed footer
        e.instruction("add sp, sp, #1024");                                     // release the frame while preserving every volatile register
    } else {
        abi::emit_frame_restore(e, FRAME);
    }
    e.instruction("ret");                                                       // preserve the legacy warning producer's live registers
    // Conditional branches stay inside this helper's Mach-O atom. Only the
    // unconditional jump crosses to the allocator's shared recovery entry.
    e.label("__rt_warning_allocation_failed");
    abi::emit_jump(e, "__rt_heap_allocation_failed");
    emit_cleanup(e);
    super::arrays::emit_native_frame_owners(e, "__rt_gc_warning_frame_owners", &[ARGS, RESULT]);
    emit_reset(e);
    emit_error_report(e);
    super::diag_html_escape::emit_diag_escape_html(e);
}

/// Records the diagnostic for `error_get_last()`.
///
/// Reached only on php-src's default path (no handler, a mask that excludes the level, or a
/// handler that returned `false`), and before `error_reporting` and `@` are read, because
/// `php_error_cb` stores the last error ahead of both. The message is the one a handler
/// receives: without the level prefix, the location suffix and the line terminator.
fn emit_record_last_error(e: &mut Emitter) {
    let arm = e.target.arch == Arch::AArch64;
    let scratch = if arm { "x10" } else { "r10" };
    abi::emit_load_symbol_to_reg(e, scratch, "_rt_diag_warning_message_len", 0);
    ins(e, "cbnz x10, __rt_warning_record_length_ready", "test r10, r10");
    if !arm {
        e.instruction("jnz __rt_warning_record_length_ready");                  // keep the length recorded before the location suffix
    }
    abi::emit_load_temporary_stack_slot(e, scratch, LENGTH);
    e.label("__rt_warning_record_length_ready");
    arg(e, 1, BUFFER);
    abi::emit_load_temporary_stack_slot(e, if arm { "x11" } else { "r11" }, PREFIX);
    ins(e, "add x1, x1, x11", "add rsi, r11");
    ins(e, "sub x2, x10, x11", "mov rdx, r10");
    if !arm {
        e.instruction("sub rdx, r11");                                          // drop the level prefix from the recorded length
    }
    ins(e, "cbz x2, __rt_warning_record_message_ready", "test rdx, rdx");
    if !arm {
        e.instruction("jz __rt_warning_record_message_ready");                  // an empty message has no terminator to strip
    }
    ins(e, "add x11, x1, x2", "lea r11, [rsi + rdx]");
    ins(e, "ldrb w11, [x11, #-1]", "movzx r11d, BYTE PTR [r11 - 1]");
    ins(e, "cmp w11, #10", "cmp r11d, 10");
    ins(e, "b.ne __rt_warning_record_message_ready", "jne __rt_warning_record_message_ready");
    ins(e, "sub x2, x2, #1", "sub rdx, 1");
    e.label("__rt_warning_record_message_ready");
    arg(e, 0, LEVEL);
    for (index, symbol) in [(3, "_php_diagnostic_file"), (4, "_php_diagnostic_file_len"), (5, "_php_diagnostic_line")] {
        abi::emit_load_symbol_to_reg(e, abi::int_arg_reg_name(e.target, index), symbol, 0);
    }
    abi::emit_call_label(e, "__rt_last_error_record");
}

/// Builds the four handler arguments with copied strings and owned boxed cells.
fn emit_arguments(e: &mut Emitter) {
    let arm = e.target.arch == Arch::AArch64;
    let result = abi::int_result_reg(e);
    let scratch = if arm { "x10" } else { "r10" };
    for (index, value) in [(0, 4), (1, 8)] {
        abi::emit_load_int_immediate(e, abi::int_arg_reg_name(e.target, index), value);
    }
    abi::emit_call_label(e, "__rt_array_new");
    crate::codegen_support::emit_array_value_type_stamp(e, result, &PhpType::Mixed);
    save(e, ARRAY);
    for index in 0..4 {
        match index {
            0 => {
                abi::emit_load_temporary_stack_slot(e, result, LEVEL);
                emit_box_current_value_as_mixed(e, &PhpType::Int);
            }
            1 => {
                let (ptr, len) = abi::string_result_regs(e);
                abi::emit_load_temporary_stack_slot(e, ptr, BUFFER);
                // A producer may append ` in <file> on line <n>` for the default output.
                // PHP's error handler receives the message alone, so prefer the length the
                // producer recorded before appending that suffix; otherwise use the whole
                // buffered diagnostic.
                abi::emit_load_symbol_to_reg(e, scratch, "_rt_diag_warning_message_len", 0);
                ins(e, "cbnz x10, __rt_warning_message_length_ready", "test r10, r10");
                if !arm { e.instruction("jnz __rt_warning_message_length_ready"); } // keep a recorded message length
                abi::emit_load_temporary_stack_slot(e, scratch, LENGTH);
                e.label("__rt_warning_message_length_ready");
                abi::emit_reg_move(e, len, scratch);
                abi::emit_load_temporary_stack_slot(e, scratch, PREFIX);
                ins(e, "add x1, x1, x10", "add rax, r10");
                ins(e, "sub x2, x2, x10", "sub rdx, r10");
                ins(e, "cbz x2, __rt_warning_message_ready", "test rdx, rdx");
                if !arm {
                    e.instruction("jz __rt_warning_message_ready");             // an empty message has no terminal byte to strip
                }
                ins(e, "add x10, x1, x2", "lea r10, [rax + rdx]");
                ins(e, "ldrb w10, [x10, #-1]", "movzx r10d, BYTE PTR [r10 - 1]");
                ins(e, "cmp w10, #10", "cmp r10d, 10");
                ins(e, "b.ne __rt_warning_message_ready", "jne __rt_warning_message_ready");
                ins(e, "sub x2, x2, #1", "sub rdx, 1");
                e.label("__rt_warning_message_ready");
                emit_box_current_value_as_mixed(e, &PhpType::Str);
            }
            2 => {
                let (ptr, len) = abi::string_result_regs(e);
                abi::emit_load_symbol_to_reg(e, ptr, "_php_diagnostic_file", 0);
                abi::emit_load_symbol_to_reg(e, len, "_php_diagnostic_file_len", 0);
                emit_box_current_value_as_mixed(e, &PhpType::Str);
            }
            _ => {
                abi::emit_load_symbol_to_reg(e, result, "_php_diagnostic_line", 0);
                emit_box_current_value_as_mixed(e, &PhpType::Int);
            }
        }
        abi::emit_load_temporary_stack_slot(e, scratch, ARRAY);
        abi::emit_store_to_address(e, result, scratch, 24 + index * 8);
    }
    abi::emit_load_temporary_stack_slot(e, result, ARRAY);
    abi::emit_load_int_immediate(e, scratch, 4);
    abi::emit_store_to_address(e, scratch, result, 0);
    emit_box_current_owned_value_as_mixed(e, &PhpType::Array(Box::new(PhpType::Mixed)));
    save(e, ARGS);
}

/// Writes the completed default-displayed diagnostic the way php prints it:
/// `Warning: message in FILE on line N` and its newline, or php's `html_errors` layout.
///
/// The joined buffer ends with the producer's terminating newline; the location goes before
/// it, from the raise site's published `_php_diagnostic_file`/`_line` (a call site publishes
/// the file its code came from, see `prepare_call_site`). A located diagnostic with a known
/// level prefix is HTML-formatted by `__rt_error_display` when `html_errors` is on; anything
/// else keeps php's plain layout. Diagnostics rendered by the interpreter carry their own
/// location and never come through here (`__elephc_eval_warning_raw` writes them directly).
fn emit_located_display(e: &mut Emitter) {
    let arm = e.target.arch == Arch::AArch64;
    let (ptr, len) = if arm { ("x1", "x2") } else { ("rdi", "rsi") };
    let scratch = if arm { "x10" } else { "r10" };
    let write = |e: &mut Emitter| abi::emit_call_label(e, "__rt_diag_write");
    // -- html_errors: hand a located, prefixed diagnostic to the shared formatter --
    abi::emit_load_symbol_to_reg(e, scratch, "_rt_html_errors", 0);
    ins(e, "cbz x10, __rt_warning_display_text", "test r10, r10");
    if !arm {
        e.instruction("jz __rt_warning_display_text");                          // html_errors is off
    }
    abi::emit_load_temporary_stack_slot(e, scratch, PREFIX);
    ins(e, "cbz x10, __rt_warning_display_text", "test r10, r10");
    if !arm {
        e.instruction("jz __rt_warning_display_text");                          // no level prefix to re-spell
    }
    abi::emit_load_symbol_to_reg(e, scratch, "_php_diagnostic_file_len", 0);
    ins(e, "cbz x10, __rt_warning_display_text", "test r10, r10");
    if !arm {
        e.instruction("jz __rt_warning_display_text");                          // no published location
    }
    abi::emit_load_temporary_stack_slot(e, ptr, BUFFER);
    abi::emit_load_temporary_stack_slot(e, len, LENGTH);
    ins(e, "add x10, x1, x2", "lea r10, [rdi + rsi]");
    ins(e, "ldrb w10, [x10, #-1]", "movzx r10d, BYTE PTR [r10 - 1]");
    ins(e, "cmp w10, #10", "cmp r10d, 10");
    ins(e, "b.ne __rt_warning_display_text", "jne __rt_warning_display_text");
    arg(e, 1, BUFFER);
    arg(e, 2, LENGTH);
    abi::emit_load_temporary_stack_slot(e, scratch, PREFIX);
    ins(e, "add x1, x1, x10", "add rsi, r10");
    ins(e, "sub x2, x2, x10", "sub rdx, r10");
    ins(e, "sub x2, x2, #1", "sub rdx, 1");
    arg(e, 0, LEVEL);
    for (index, symbol) in [(3, "_php_diagnostic_file"), (4, "_php_diagnostic_file_len"), (5, "_php_diagnostic_line")] {
        abi::emit_load_symbol_to_reg(e, abi::int_arg_reg_name(e.target, index), symbol, 0);
    }
    abi::emit_call_label(e, "__rt_error_display");
    abi::emit_jump(e, "__rt_warning_display_done");
    // -- plain layout: php-src prefixes every displayed diagnostic with one newline --
    e.label("__rt_warning_display_text");
    abi::emit_symbol_address(e, ptr, "_rt_diag_leading_newline");
    abi::emit_load_int_immediate(e, len, 1);
    write(e);
    abi::emit_load_temporary_stack_slot(e, len, LENGTH);
    ins(e, "cbz x2, __rt_warning_display_plain", "test rsi, rsi");
    if !arm {
        e.instruction("jz __rt_warning_display_plain");                         // an empty message has no newline to place the location before
    }
    abi::emit_load_temporary_stack_slot(e, ptr, BUFFER);
    ins(e, "add x10, x1, x2", "lea r10, [rdi + rsi]");
    ins(e, "ldrb w10, [x10, #-1]", "movzx r10d, BYTE PTR [r10 - 1]");
    ins(e, "cmp w10, #10", "cmp r10d, 10");
    ins(e, "b.ne __rt_warning_display_plain", "jne __rt_warning_display_plain");
    abi::emit_load_symbol_to_reg(e, if arm { "x10" } else { "r10" }, "_php_diagnostic_file_len", 0);
    ins(e, "cbz x10, __rt_warning_display_plain", "test r10, r10");
    if !arm {
        e.instruction("jz __rt_warning_display_plain");                         // no published location: keep php's bare line
    }
    abi::emit_load_temporary_stack_slot(e, ptr, BUFFER);
    abi::emit_load_temporary_stack_slot(e, len, LENGTH);
    ins(e, "sub x2, x2, #1", "sub rsi, 1");
    write(e);
    abi::emit_symbol_address(e, ptr, "_rt_diag_in_text");
    abi::emit_load_int_immediate(e, len, 4);
    write(e);
    abi::emit_load_symbol_to_reg(e, ptr, "_php_diagnostic_file", 0);
    abi::emit_load_symbol_to_reg(e, len, "_php_diagnostic_file_len", 0);
    write(e);
    abi::emit_symbol_address(e, ptr, "_rt_diag_on_line_text");
    abi::emit_load_int_immediate(e, len, 9);
    write(e);
    abi::emit_load_symbol_to_reg(e, abi::int_result_reg(e), "_php_diagnostic_line", 0);
    abi::emit_call_label(e, "__rt_itoa");
    if !arm {
        e.instruction("mov rdi, rax");                                          // the rendered line number becomes the write buffer
        e.instruction("mov rsi, rdx");                                          // and its length the write length
    }
    write(e);
    abi::emit_symbol_address(e, ptr, "_heap_stats_nl");
    abi::emit_load_int_immediate(e, len, 1);
    write(e);
    abi::emit_jump(e, "__rt_warning_display_done");
    e.label("__rt_warning_display_plain");
    abi::emit_load_temporary_stack_slot(e, ptr, BUFFER);
    abi::emit_load_temporary_stack_slot(e, len, LENGTH);
    write(e);
    e.label("__rt_warning_display_done");
}

/// Publishes an owning cleanup activation before entering arbitrary user code.
fn emit_activation(e: &mut Emitter) {
    let scratch = if e.target.arch == Arch::AArch64 { "x10" } else { "r10" };
    abi::emit_load_symbol_to_reg(e, scratch, "_exc_call_frame_top", 0);
    abi::emit_store_to_sp(e, scratch, ACTIVATION);
    abi::emit_symbol_address(e, scratch, "__rt_warning_cleanup");
    abi::emit_store_to_sp(e, scratch, ACTIVATION + 8);
    abi::emit_temporary_stack_address(e, scratch, 0);
    abi::emit_store_to_sp(e, scratch, ACTIVATION + 16);
    abi::emit_load_int_immediate(e, scratch, 0);
    abi::emit_store_to_sp(e, scratch, ACTIVATION + 24);
    abi::emit_store_to_sp(e, scratch, ACTIVATION + 32);
    abi::emit_store_to_sp(e, scratch, ACTIVATION + 40);
    abi::emit_symbol_address(e, scratch, "__rt_gc_warning_frame_owners");
    abi::emit_store_to_sp(
        e,
        scratch,
        ACTIVATION + crate::codegen_support::try_handlers::ACTIVATION_OWNER_VISITOR_OFFSET,
    );
    abi::emit_temporary_stack_address(e, scratch, ACTIVATION);
    abi::emit_store_reg_to_symbol(e, scratch, "_exc_call_frame_top", 0);
}

/// Releases the detached warning buffer and any constructed callback/result boxes.
fn emit_cleanup(e: &mut Emitter) {
    let a0 = abi::int_arg_reg_name(e.target, 0);
    let result = abi::int_result_reg(e);
    e.label_global("__rt_warning_cleanup");
    abi::emit_frame_prologue(e, 32);
    abi::emit_store_to_sp(e, a0, 0);
    for (offset, helper) in [(ARGS, "__rt_decref_mixed"), (RESULT, "__rt_decref_mixed")] {
        abi::emit_load_temporary_stack_slot(e, result, 0);
        let record = if e.target.arch == Arch::AArch64 { "x10" } else { "r10" };
        abi::emit_reg_move(e, record, result);
        abi::emit_load_from_address(e, result, record, offset);
        abi::emit_load_int_immediate(e, if e.target.arch == Arch::AArch64 { "x11" } else { "r11" }, 0);
        abi::emit_store_to_address(e, if e.target.arch == Arch::AArch64 { "x11" } else { "r11" }, record, offset);
        abi::emit_call_label(e, helper);
    }
    abi::emit_load_temporary_stack_slot(e, a0, 0);
    abi::emit_load_from_address(e, a0, a0, BUFFER);
    abi::emit_call_label(e, &e.target.extern_symbol("free"));
    abi::emit_frame_restore(e, 32);
    e.instruction("ret");                                                       // release warning-owned state on normal return and native unwind
}

/// Discards incomplete diagnostic fragments at request/process teardown.
fn emit_reset(e: &mut Emitter) {
    e.label_global("__rt_diag_reset");
    abi::emit_frame_prologue(e, 16);
    let a0 = abi::int_arg_reg_name(e.target, 0);
    abi::emit_load_symbol_to_reg(e, a0, "_rt_diag_pending_ptr", 0);
    abi::emit_call_label(e, &e.target.extern_symbol("free"));
    abi::emit_store_zero_to_symbol(e, "_rt_diag_pending_ptr", 0);
    abi::emit_store_zero_to_symbol(e, "_rt_diag_pending_len", 0);
    abi::emit_frame_restore(e, 16);
    e.instruction("ret");                                                       // never join warning fragments from distinct web requests
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::{AppleVariant, Platform, Target};

    /// All supported targets emit the owning dispatcher, full register saves, and mangled libc calls.
    #[test]
    fn warning_dispatch_emits_every_supported_target() {
        for target in [
            Target::new(Platform::MacOS, Arch::AArch64),
            Target::new_apple(Arch::AArch64, AppleVariant::IOS),
            Target::new_apple(Arch::AArch64, AppleVariant::IOSSimulator),
            Target::new(Platform::Linux, Arch::AArch64),
            Target::new(Platform::Linux, Arch::X86_64),
        ] {
            let mut emitter = Emitter::new(target);
            emit_warning_dispatch(&mut emitter);
            let asm = emitter.output();
            for symbol in ["__rt_diag_warning:", "__rt_diag_warning_fragment:", "__rt_warning_append:", "__rt_warning_cleanup:", "__rt_diag_reset:", "__rt_error_handler_invoke"] {
                assert!(asm.contains(symbol), "{target:?}: {symbol}");
            }
            assert!(asm.contains(&target.extern_symbol("realloc")), "{target:?}");
            assert!(!asm.contains(".globl __rt_warning_append"), "{target:?}: continuation is not a call entry");
            assert!(!asm.contains(".text.__rt_warning_append"), "{target:?}: continuation must inherit its frame");
            assert!(asm.contains(if target.arch == Arch::AArch64 { "str q31" } else { "movdqu XMMWORD PTR" }), "{target:?}");
            assert!(asm.contains("__rt_warning_allocation_failed:"), "{target:?}");
            assert!(asm.contains(if target.arch == Arch::AArch64 {
                "b __rt_heap_allocation_failed"
            } else {
                "jmp __rt_heap_allocation_failed"
            }), "{target:?}");
            assert!(!asm.contains("__rt_heap_exhausted"), "{target:?}: allocator-local label escaped");
        }
    }
}

/// Frame offsets of the six arguments the shared error report spills.
const REPORT_ARGS: usize = 6;
const REPORT_FRAME: usize = 64;

/// Emits `__rt_user_error_report` and `__rt_error_display`, shared by every `trigger_error()`
/// site and by located engine warnings under `html_errors`.
///
/// Both take `(level, message, message_len, file, file_len, line)` in the integer argument
/// registers. The report records `error_get_last()`, then displays unless `error_reporting`
/// masks the level; the display writes `category: message in file on line N` in the plain or
/// `html_errors` layout through `__rt_diag_write`, which honours `@` and `display_errors`.
fn emit_error_report(e: &mut Emitter) {
    let arm = e.target.arch == Arch::AArch64;
    let (ptr, len) = if arm { ("x1", "x2") } else { ("rdi", "rsi") };
    let result = abi::int_result_reg(e);
    let scratch = if arm { "x10" } else { "r10" };
    let spill = |e: &mut Emitter| {
        abi::emit_frame_prologue(e, REPORT_FRAME);
        for index in 0..REPORT_ARGS {
            abi::emit_store_to_sp(e, abi::int_arg_reg_name(e.target, index), index * 8);
        }
    };
    let reload = |e: &mut Emitter| {
        for index in 0..REPORT_ARGS {
            abi::emit_load_temporary_stack_slot(e, abi::int_arg_reg_name(e.target, index), index * 8);
        }
    };

    e.label_global("__rt_user_error_report");
    spill(e);
    abi::emit_call_label(e, "__rt_last_error_record");
    abi::emit_load_temporary_stack_slot(e, scratch, 0);
    abi::emit_load_symbol_to_reg(e, result, "_php_error_reporting", 0);
    ins(e, "and x0, x0, x10", "and rax, r10");
    abi::emit_branch_if_int_result_zero(e, "__rt_user_error_report_done");
    reload(e);
    abi::emit_call_label(e, "__rt_error_display");
    e.label("__rt_user_error_report_done");
    abi::emit_frame_restore(e, REPORT_FRAME);
    e.instruction("ret");                                                       // return to the raising site

    e.label_global("__rt_error_display");
    spill(e);
    let piece = |e: &mut Emitter, plain: (&str, usize), html: (&str, usize), tag: &str| {
        let html_label = format!("__rt_error_display_{tag}_html");
        let done_label = format!("__rt_error_display_{tag}_done");
        abi::emit_load_symbol_to_reg(e, scratch, "_rt_html_errors", 0);
        ins(e, &format!("cbnz x10, {html_label}"), "test r10, r10");
        if !arm {
            e.instruction(&format!("jnz {html_label}"));                        // html_errors is on
        }
        abi::emit_symbol_address(e, ptr, plain.0);
        abi::emit_load_int_immediate(e, len, plain.1 as i64);
        abi::emit_jump(e, &done_label);
        e.label(&html_label);
        abi::emit_symbol_address(e, ptr, html.0);
        abi::emit_load_int_immediate(e, len, html.1 as i64);
        e.label(&done_label);
        abi::emit_call_label(e, "__rt_diag_write");
    };
    // -- the plain layout opens with one newline; the HTML wrapper brings its own `<br />` --
    abi::emit_load_symbol_to_reg(e, scratch, "_rt_html_errors", 0);
    ins(e, "cbnz x10, __rt_error_display_category", "test r10, r10");
    if !arm {
        e.instruction("jnz __rt_error_display_category");                       // no leading newline in HTML
    }
    abi::emit_symbol_address(e, ptr, "_rt_diag_leading_newline");
    abi::emit_load_int_immediate(e, len, 1);
    abi::emit_call_label(e, "__rt_diag_write");
    // -- category from the level: fatal, warning, notice, otherwise deprecated --
    e.label("__rt_error_display_category");
    abi::emit_load_temporary_stack_slot(e, result, 0);
    for (levels, tag) in [(&[256][..], "fatal"), (&[512, 2][..], "warning"), (&[1024, 8][..], "notice")] {
        for level in levels {
            ins(e, &format!("cmp x0, #{level}"), &format!("cmp rax, {level}"));
            ins(e, &format!("b.eq __rt_error_display_is_{tag}"), &format!("je __rt_error_display_is_{tag}"));
        }
    }
    for (tag, label) in [("deprecated", "Deprecated"), ("fatal", "Fatal error"), ("warning", "Warning"), ("notice", "Notice")] {
        e.label(&format!("__rt_error_display_is_{tag}"));
        piece(
            e,
            (&format!("_rt_diag_{tag}_plain"), label.len() + 2),
            (&format!("_rt_diag_{tag}_html"), label.len() + 17),
            tag,
        );
        abi::emit_jump(e, "__rt_error_display_message");
    }
    e.label("__rt_error_display_message");
    abi::emit_load_temporary_stack_slot(e, ptr, 8);
    abi::emit_load_temporary_stack_slot(e, len, 16);
    abi::emit_call_label(e, "__rt_diag_write");
    piece(e, ("_rt_diag_in_text", 4), ("_rt_diag_in_html", 7), "in");
    abi::emit_load_temporary_stack_slot(e, ptr, 24);
    abi::emit_load_temporary_stack_slot(e, len, 32);
    abi::emit_call_label(e, "__rt_diag_write");
    piece(e, ("_rt_diag_on_line_text", 9), ("_rt_diag_on_line_html", 16), "line");
    abi::emit_load_temporary_stack_slot(e, result, 40);
    abi::emit_call_label(e, "__rt_itoa");
    if !arm {
        e.instruction("mov rdi, rax");                                          // the rendered line number becomes the write buffer
        e.instruction("mov rsi, rdx");                                          // and its length the write length
    }
    abi::emit_call_label(e, "__rt_diag_write");
    piece(e, ("_heap_stats_nl", 1), ("_rt_diag_end_html", 11), "end");
    abi::emit_frame_restore(e, REPORT_FRAME);
    e.instruction("ret");                                                       // every fragment is written
}
