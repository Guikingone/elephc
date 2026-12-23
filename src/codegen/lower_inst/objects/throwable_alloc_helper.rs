//! Purpose:
//! Emits the allocate-and-stamp sequence of a built-in Throwable `new` once per class instead of
//! once per `throw new X(...)` site.
//!
//! Called from:
//! - `super::throwable_new::emit_throwable_allocation()` at every compact-payload Throwable `new`.
//!
//! Key details:
//! - Measured on the Chirper app: 98.6 k Throwable constructions, each carrying the heap
//!   allocation, one zero store per payload word, the heap kind, the object handle, the class id,
//!   the creation line and the source file: ~35 instructions of identical text per site.
//! - The helper is keyed by (class id, payload size, line source). The site passes the creation
//!   line in the second argument register and the address of a `{file ptr, file len}` record in the
//!   third (zero keeps the module path the allocation already stamped); the object comes back in
//!   the integer result register. The sequence is MOVED, not rewritten: the same instructions run
//!   in the same order, reading the line and file from registers instead of immediates.
//! - `--counters` and `--instrument` keep the inline form.

use super::*;
use crate::codegen_support::throwable_layout;

/// Returns whether this body may route Throwable allocations through the shared helper.
pub(super) fn shares_throwable_allocation(ctx: &mut FunctionContext<'_>) -> bool {
    crate::codegen::shared_static_throw::module_shares_static_throw(ctx.module, ctx.shared)
}

/// Emits the call to the per-class allocation helper, emitting its body on first use.
///
/// `file` is the static `{label, len}` of an included file's path, or `None` for the module path.
pub(super) fn emit_shared_throwable_allocation(
    ctx: &mut FunctionContext<'_>,
    class_name: &str,
    class_id: u64,
    payload_size: usize,
    creation_line: u32,
    runtime_line: bool,
    file: Option<(String, usize)>,
) {
    let key = format!("throwable_alloc:{}:{}:{}", class_id, payload_size, runtime_line);
    let label = ctx.keyed_global_label(&key, "throwable_alloc");
    if ctx.shared.first_keyed_helper_emission(&key) {
        emit_helper_body(ctx, &key, &label, class_name, class_id, payload_size, runtime_line);
    }
    let target = ctx.emitter.target;
    let line_reg = abi::int_arg_reg_name(target, 1);
    let file_reg = abi::int_arg_reg_name(target, 2);
    abi::emit_load_int_immediate(ctx.emitter, line_reg, i64::from(creation_line));
    match file {
        Some((path_label, len)) => {
            let record = ctx.data.add_words(vec![
                crate::codegen::data_section::DataWord::Symbol(path_label),
                crate::codegen::data_section::DataWord::U64(len as u64),
            ]);
            abi::emit_symbol_address(ctx.emitter, file_reg, &record);
        }
        None => abi::emit_load_int_immediate(ctx.emitter, file_reg, 0),
    }
    abi::emit_call_label(ctx.emitter, &label);
}

/// Emits the helper body: allocation, kind, handle, class id, creation line and file.
fn emit_helper_body(
    ctx: &mut FunctionContext<'_>,
    key: &str,
    label: &str,
    _class_name: &str,
    class_id: u64,
    payload_size: usize,
    runtime_line: bool,
) {
    let frame_slot_base = ctx.emitter.frame_slot_base.take();
    let scope = ctx.emitter.begin_out_of_line();
    ctx.emit_keyed_helper(key, |ctx| {
        let target = ctx.emitter.target;
        let line_reg = abi::int_arg_reg_name(target, 1);
        let file_reg = abi::int_arg_reg_name(target, 2);
        let keep_file = ctx.next_label("throwable_alloc_default_file");
        ctx.emitter.label_global(label);
        match target.arch {
            Arch::AArch64 => {
                ctx.emitter.instruction("stp x29, x30, [sp, #-16]!");           // save the frame pointer and return address across the allocation calls
                ctx.emitter.instruction("mov x29, sp");                         // establish the helper frame
            }
            Arch::X86_64 => {
                ctx.emitter.instruction("push rbp");                            // save the caller frame pointer
                ctx.emitter.instruction("mov rbp, rsp");                        // establish the helper frame (rsp is 16-byte aligned again)
            }
        }
        abi::emit_push_reg_pair(ctx.emitter, line_reg, file_reg);
        throwable_layout::emit_allocate(ctx.emitter, payload_size);
        match target.arch {
            Arch::AArch64 => {
                ctx.emitter.instruction("mov x9, #6");                          // heap kind 6 marks runtime object payloads
                ctx.emitter.instruction("str x9, [x0, #-8]");                   // stamp the heap header before the Throwable payload
                ctx.emitter.instruction("bl __rt_object_handle_acquire");       // bind the new object to its PHP object handle
                ctx.emitter.instruction(&format!("mov x9, #{}", class_id));     // materialize the Throwable runtime class id
                ctx.emitter.instruction("str x9, [x0]");                        // store class id at payload offset zero
                abi::emit_pop_reg_pair(ctx.emitter, "x9", "x10");
                if runtime_line {
                    let site = abi::php_site_symbol(&ctx.emitter.target);
                    abi::emit_load_symbol_to_reg(ctx.emitter, "x9", &site, 0);
                    ctx.emitter.instruction("ldr x9, [x9, #8]");                // the published site's line
                }
                ctx.emitter.instruction(&format!("str x9, [x0, #{}]", throwable_layout::LINE_OFFSET)); // record the creation line
                ctx.emitter.instruction(&format!("cbz x10, {keep_file}"));      // no file record: the allocation stamped the module path
                ctx.emitter.instruction("ldr x9, [x10]");                       // included file path pointer
                ctx.emitter.instruction(&format!("str x9, [x0, #{}]", throwable_layout::FILE_OFFSET)); // store the file pointer
                ctx.emitter.instruction("ldr x9, [x10, #8]");                   // included file path length
                ctx.emitter.instruction(&format!("str x9, [x0, #{}]", throwable_layout::FILE_OFFSET + 8)); // store the file length
                ctx.emitter.label(&keep_file);
                if runtime_line {
                    throwable_layout::emit_file_from_published_site(ctx.emitter, "x0", "x9", "x10");
                }
                ctx.emitter.instruction(&format!("str xzr, [x0, #{}]", throwable_layout::PREVIOUS_OFFSET)); // previous defaults to null until constructor init
                ctx.emitter.instruction("ldp x29, x30, [sp], #16");             // restore the frame pointer and return address
                ctx.emitter.instruction("ret");                                 // the Throwable is in x0
            }
            Arch::X86_64 => {
                ctx.emitter.instruction(&format!(
                    "mov r10, 0x{:x}",
                    crate::codegen_support::sentinels::x86_64_heap_kind_word(6)
                ));                                                             // materialize the x86_64 Throwable heap kind word
                ctx.emitter.instruction("mov QWORD PTR [rax - 8], r10");        // stamp the heap header before the Throwable payload
                ctx.emitter.instruction("call __rt_object_handle_acquire");     // bind the new object to its PHP object handle
                ctx.emitter.instruction(&format!("mov r10, {}", class_id));     // materialize the Throwable runtime class id
                ctx.emitter.instruction("mov QWORD PTR [rax], r10");            // store class id at payload offset zero
                abi::emit_pop_reg_pair(ctx.emitter, "r10", "r11");
                if runtime_line {
                    let site = abi::php_site_symbol(&ctx.emitter.target);
                    abi::emit_load_symbol_to_reg(ctx.emitter, "r10", &site, 0);
                    ctx.emitter.instruction("mov r10, QWORD PTR [r10 + 8]");    // the published site's line
                }
                ctx.emitter.instruction(&format!("mov QWORD PTR [rax + {}], r10", throwable_layout::LINE_OFFSET)); // record the creation line
                ctx.emitter.instruction("test r11, r11");                       // is there an included-file record?
                ctx.emitter.instruction(&format!("jz {keep_file}"));            // no: the allocation stamped the module path
                ctx.emitter.instruction("mov r10, QWORD PTR [r11]");            // included file path pointer
                ctx.emitter.instruction(&format!("mov QWORD PTR [rax + {}], r10", throwable_layout::FILE_OFFSET)); // store the file pointer
                ctx.emitter.instruction("mov r10, QWORD PTR [r11 + 8]");        // included file path length
                ctx.emitter.instruction(&format!("mov QWORD PTR [rax + {}], r10", throwable_layout::FILE_OFFSET + 8)); // store the file length
                ctx.emitter.label(&keep_file);
                if runtime_line {
                    throwable_layout::emit_file_from_published_site(ctx.emitter, "rax", "r10", "r11");
                }
                ctx.emitter.instruction(&format!("mov QWORD PTR [rax + {}], 0", throwable_layout::PREVIOUS_OFFSET)); // previous defaults to null until constructor init
                ctx.emitter.instruction("pop rbp");                             // restore the caller frame pointer
                ctx.emitter.instruction("ret");                                 // the Throwable is in rax
            }
        }
    });
    ctx.emitter.end_out_of_line(scope);
    ctx.emitter.frame_slot_base = frame_slot_base;
}
