//! Purpose:
//! Emits the routine that raises an argument error found by a runtime callable invoker the way
//! php raises it: from inside the callee, with the callee's declaration line and its frame.
//!
//! Called from:
//! - `crate::codegen::lower_inst::literal_parameter_guards`, whose shared refusals end here.
//!
//! Key details:
//! - An invoker checks boxed arguments before it enters the callee, so no activation of the callee
//!   exists. The routine links one for the time the trace is captured, on its own stack.
//! - The invoker frame is still current: it holds the descriptor and the boxed argument array.
//!   The descriptor's signature record carries the declaration site, and its invocation record
//!   the frame's function, class and call type.
//! - The refused parameter's index is still in the word the refusal pushed: the parameter's own
//!   declaration line is the error's, and -1 stands for the variadic parameter.
//! - An internal callee has no declaration site: php then names the published call site.

use crate::codegen::runtime_callable_invoker::{INVOKER_ARG_ARRAY_OFFSET, INVOKER_DESCRIPTOR_OFFSET};
use crate::codegen_support::abi;
use crate::codegen_support::arrays::emit_array_value_type_stamp;
use crate::codegen_support::callable_descriptor::{
    CALLABLE_DESC_INVOCATION_OFFSET, CALLABLE_DESC_SIGNATURE_OFFSET, CALLABLE_INVOCATION_FRAME_INFO_OFFSET,
    CALLABLE_SIG_DECL_SITE_OFFSET, CALLABLE_SIG_PARAM_LINES_OFFSET, CALLABLE_SIG_VARIADIC_INDEX_OFFSET,
};
use crate::codegen_support::data_section::{DataSection, DataWord};
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;
use crate::codegen_support::sentinels::THROWABLE_CREATION_LINE_OFFSET;
use crate::codegen_support::throwable_layout::FILE_OFFSET;
use crate::types::PhpType;

/// Raises the persisted message in the string-result registers as a `TypeError` of the callee the
/// current invoker frame is about to enter.
pub(super) const INVOKED_CALLEE_TYPE_ERROR: &str = "_eir_invoked_callee_type_error";
/// Frame reader of the temporary activation the routine links.
const INVOKED_CALLEE_READER: &str = "_eir_invoked_callee_frame_reader";
/// Bytes of the routine's block: the activation record, the Throwable, and padding.
const BLOCK_BYTES: usize = 80;
/// Offset of the Throwable in the block, after the seven words of the activation record.
const THROWABLE_SLOT: usize = 64;

/// Emits the routine and its frame reader, once per program. `source_path` is the entry file, which
/// a zero file descriptor stands for.
pub(super) fn emit(emitter: &mut Emitter, data: &mut DataSection, source_path: Option<&str>) {
    let (file, file_len) = data.add_string(source_path.unwrap_or("Unknown").as_bytes());
    let entry_file = data.add_words(vec![DataWord::Symbol(file), DataWord::U64(file_len as u64)]);
    emitter.blank();
    emitter.comment("argument TypeError raised in the callee of a runtime invoker");
    emitter.label_global(INVOKED_CALLEE_TYPE_ERROR);
    super::literal_parameter_guards::emit_persisted_message_throwable(emitter, "_spl_type_error_class_id");
    match emitter.target.arch {
        Arch::AArch64 => emit_raise_aarch64(emitter),
        Arch::X86_64 => emit_raise_x86_64(emitter),
    }
    emitter.blank();
    emitter.comment("frame reader of an invoked callee that refused its arguments");
    emitter.label(INVOKED_CALLEE_READER);
    match emitter.target.arch {
        Arch::AArch64 => emit_reader_aarch64(emitter, &entry_file),
        Arch::X86_64 => emit_reader_x86_64(emitter, &entry_file),
    }
}

/// ARM64 tail: locates the Throwable in `x0`, captures the trace under the callee's activation and
/// enters the unwinder.
fn emit_raise_aarch64(emitter: &mut Emitter) {
    let site = abi::php_site_symbol(&emitter.target);
    emitter.instruction("ldr x15, [sp]");                                       // the refused parameter's index, -1 for the variadic one
    emitter.instruction(&format!("sub sp, sp, #{BLOCK_BYTES}"));                // the activation record and the Throwable
    emitter.instruction(&format!("str x0, [sp, #{THROWABLE_SLOT}]"));           // keep the Throwable across the capture
    // -- the declaration site, or the published call site of an internal callee --
    abi::emit_load_symbol_to_reg(emitter, "x12", &site, 0);
    emitter.instruction("mov x14, #0");                                         // no parameter-line table yet
    abi::load_at_offset(emitter, "x9", INVOKER_DESCRIPTOR_OFFSET);
    emitter.instruction(&format!("ldr x10, [x9, #{CALLABLE_DESC_SIGNATURE_OFFSET}]")); // the callee's signature record
    emitter.instruction("cbz x10, 1f");                                         // no signature: name the call site
    emitter.instruction(&format!("ldr x14, [x10, #{CALLABLE_SIG_PARAM_LINES_OFFSET}]"));// the parameters' own lines, or 0
    emitter.instruction(&format!("ldr x11, [x10, #{CALLABLE_SIG_VARIADIC_INDEX_OFFSET}]"));// the variadic parameter's index
    emitter.instruction("cmp x15, #0");                                         // a collected argument?
    emitter.instruction("csel x15, x15, x11, ge");                              // it belongs to the variadic parameter
    emitter.instruction(&format!("add x10, x10, #{CALLABLE_SIG_DECL_SITE_OFFSET}")); // its (file, line) declaration site
    emitter.instruction("ldr x11, [x10, #8]");                                  // the declaration line
    emitter.instruction("cmp x11, #0");                                         // does the callee have one?
    emitter.instruction("csel x10, x10, x12, ne");                              // an internal callee names the call site
    emitter.instruction("b 2f");                                                // the site is selected
    emitter.label("1");
    emitter.instruction("mov x10, x12");                                        // the published call site
    emitter.label("2");
    emitter.instruction("ldp x13, x11, [x10]");                                 // the site's file descriptor and line
    emitter.instruction("cbz x14, 5f");                                         // every parameter is on the declaration's line
    emitter.instruction("ldr x11, [x14, x15, lsl #3]");                         // the refused parameter's own line
    emitter.label("5");
    emitter.instruction(&format!("str x11, [x0, #{THROWABLE_CREATION_LINE_OFFSET}]")); // getLine()
    emitter.instruction("cbz x13, 3f");                                         // zero is the entry file, already stamped
    emitter.instruction("ldp x10, x11, [x13]");                                 // the file's path pointer and length
    abi::emit_store_to_address(emitter, "x10", "x0", FILE_OFFSET);
    abi::emit_store_to_address(emitter, "x11", "x0", FILE_OFFSET + 8);
    emitter.label("3");
    // -- link the callee's activation while the trace is captured --
    abi::emit_load_symbol_to_reg(emitter, "x10", "_exc_call_frame_top", 0);
    emitter.instruction("stp x10, xzr, [sp]");                                  // [0] the previous activation, [8] no cleanup
    abi::emit_symbol_address(emitter, "x11", INVOKED_CALLEE_READER);
    emitter.instruction("stp x29, x11, [sp, #16]");                             // [16] the invoker frame, [24] its reader
    emitter.instruction("ldp x13, x11, [x12]");                                 // the call site's file descriptor and line
    emitter.instruction("stp x11, x13, [sp, #32]");                             // [32] caller line, [40] caller file
    emitter.instruction("str xzr, [sp, #48]");                                  // [48] no owner visitor
    // Loading a symbol overwrites x9, so the descriptor is read again.
    abi::load_at_offset(emitter, "x9", INVOKER_DESCRIPTOR_OFFSET);
    emitter.instruction(&format!("ldr x9, [x9, #{CALLABLE_DESC_INVOCATION_OFFSET}]")); // the callee's invocation record
    emitter.instruction("cbz x9, 4f");                                          // unknown callee: no frame
    emitter.instruction(&format!("ldr x9, [x9, #{CALLABLE_INVOCATION_FRAME_INFO_OFFSET}]")); // its frame description
    emitter.instruction("cbz x9, 4f");                                          // unnamed callee: no frame
    emitter.instruction("mov x11, sp");                                         // the record's address
    abi::emit_store_reg_to_symbol(emitter, "x11", "_exc_call_frame_top", 0);
    emitter.label("4");
    emitter.instruction("bl __rt_throwable_capture_trace");                     // record the callee and its callers
    emitter.instruction("ldr x10, [sp]");                                       // the invoker's own activation
    abi::emit_store_reg_to_symbol(emitter, "x10", "_exc_call_frame_top", 0);
    emitter.instruction(&format!("ldr x0, [sp, #{THROWABLE_SLOT}]"));           // reload the Throwable
    emitter.instruction(&format!("add sp, sp, #{BLOCK_BYTES}"));                // drop the block
    abi::emit_store_reg_to_symbol(emitter, "x0", "_exc_value", 0);
    emitter.instruction("b __rt_throw_current");                                // unwind the argument owners to the PHP catch
}

/// x86_64 tail of the routine; see [`emit_raise_aarch64`]. The Throwable arrives in `rax`.
fn emit_raise_x86_64(emitter: &mut Emitter) {
    let site = abi::php_site_symbol(&emitter.target);
    emitter.instruction("mov rcx, QWORD PTR [rsp]");                            // the refused parameter's index, -1 for the variadic one
    emitter.instruction(&format!("sub rsp, {BLOCK_BYTES}"));                    // the activation record and the Throwable
    emitter.instruction(&format!("mov QWORD PTR [rsp + {THROWABLE_SLOT}], rax")); // keep the Throwable across the capture
    // -- the declaration site, or the published call site of an internal callee --
    abi::emit_load_symbol_to_reg(emitter, "r8", &site, 0);
    emitter.instruction("xor edx, edx");                                        // no parameter-line table yet
    abi::load_at_offset(emitter, "r9", INVOKER_DESCRIPTOR_OFFSET);
    emitter.instruction("mov r10, r8");                                         // the published call site by default
    emitter.instruction(&format!("mov r11, QWORD PTR [r9 + {CALLABLE_DESC_SIGNATURE_OFFSET}]")); // the callee's signature record
    emitter.instruction("test r11, r11");                                       // does the callee have a signature?
    emitter.instruction("jz 1f");                                               // no: name the call site
    emitter.instruction(&format!("mov rdx, QWORD PTR [r11 + {CALLABLE_SIG_PARAM_LINES_OFFSET}]"));// the parameters' own lines, or 0
    emitter.instruction("test rcx, rcx");                                       // a collected argument?
    emitter.instruction(&format!("cmovs rcx, QWORD PTR [r11 + {CALLABLE_SIG_VARIADIC_INDEX_OFFSET}]"));// it belongs to the variadic parameter
    emitter.instruction(&format!("add r11, {CALLABLE_SIG_DECL_SITE_OFFSET}"));  // its (file, line) declaration site
    emitter.instruction("cmp QWORD PTR [r11 + 8], 0");                          // does the callee have a declaration line?
    emitter.instruction("cmovne r10, r11");                                     // an internal callee names the call site
    emitter.label("1");
    emitter.instruction("mov r11, QWORD PTR [r10 + 8]");                        // the site's line
    emitter.instruction("test rdx, rdx");                                       // is a parameter on a line of its own?
    emitter.instruction("jz 5f");                                               // no: the declaration's line
    emitter.instruction("mov r11, QWORD PTR [rdx + rcx * 8]");                  // the refused parameter's own line
    emitter.label("5");
    emitter.instruction(&format!("mov QWORD PTR [rax + {THROWABLE_CREATION_LINE_OFFSET}], r11")); // getLine()
    emitter.instruction("mov r10, QWORD PTR [r10]");                            // the site's file descriptor
    emitter.instruction("test r10, r10");                                       // is it the entry file?
    emitter.instruction("jz 3f");                                               // already stamped by the allocation
    emitter.instruction("mov r11, QWORD PTR [r10]");                            // the file's path pointer
    abi::emit_store_to_address(emitter, "r11", "rax", FILE_OFFSET);
    emitter.instruction("mov r11, QWORD PTR [r10 + 8]");                        // the file's path length
    abi::emit_store_to_address(emitter, "r11", "rax", FILE_OFFSET + 8);
    emitter.label("3");
    // -- link the callee's activation while the trace is captured --
    abi::emit_load_symbol_to_reg(emitter, "r10", "_exc_call_frame_top", 0);
    emitter.instruction("mov QWORD PTR [rsp], r10");                            // [0] the previous activation
    emitter.instruction("mov QWORD PTR [rsp + 8], 0");                          // [8] no cleanup callback
    emitter.instruction("mov QWORD PTR [rsp + 16], rbp");                       // [16] the invoker frame
    abi::emit_symbol_address(emitter, "r11", INVOKED_CALLEE_READER);
    emitter.instruction("mov QWORD PTR [rsp + 24], r11");                       // [24] the callee's frame reader
    emitter.instruction("mov r11, QWORD PTR [r8 + 8]");                         // the call site's line
    emitter.instruction("mov QWORD PTR [rsp + 32], r11");                       // [32] caller line
    emitter.instruction("mov r11, QWORD PTR [r8]");                             // the call site's file descriptor
    emitter.instruction("mov QWORD PTR [rsp + 40], r11");                       // [40] caller file
    emitter.instruction("mov QWORD PTR [rsp + 48], 0");                         // [48] no owner visitor
    emitter.instruction(&format!("mov r9, QWORD PTR [r9 + {CALLABLE_DESC_INVOCATION_OFFSET}]")); // the callee's invocation record
    emitter.instruction("test r9, r9");                                         // is the callee known?
    emitter.instruction("jz 4f");                                               // no frame for an unknown callee
    emitter.instruction(&format!("cmp QWORD PTR [r9 + {CALLABLE_INVOCATION_FRAME_INFO_OFFSET}], 0")); // is the callee named?
    emitter.instruction("je 4f");                                               // no frame for an unnamed callee
    emitter.instruction("mov r11, rsp");                                        // the record's address
    abi::emit_store_reg_to_symbol(emitter, "r11", "_exc_call_frame_top", 0);
    emitter.label("4");
    emitter.instruction("mov r12, rsp");                                        // the block, while the call needs an aligned stack
    emitter.instruction("and rsp, -16");                                        // align for the call below
    emitter.instruction("call __rt_throwable_capture_trace");                   // record the callee and its callers
    emitter.instruction("mov rsp, r12");                                        // back to the block
    emitter.instruction("mov r10, QWORD PTR [rsp]");                            // the invoker's own activation
    abi::emit_store_reg_to_symbol(emitter, "r10", "_exc_call_frame_top", 0);
    emitter.instruction(&format!("mov rax, QWORD PTR [rsp + {THROWABLE_SLOT}]")); // reload the Throwable
    emitter.instruction(&format!("add rsp, {BLOCK_BYTES}"));                    // drop the block
    abi::emit_store_reg_to_symbol(emitter, "rax", "_exc_value", 0);
    emitter.instruction("jmp __rt_throw_current");                              // unwind the argument owners to the PHP catch
}

/// ARM64 frame reader: `x0` is the record; returns the owned boxed frame hash in `x0`. The
/// arguments are the values of the invoker's boxed container, in order: a spread or named call
/// passes a hash, and a list may hold unboxed elements, so they are copied to a list of boxes.
fn emit_reader_aarch64(emitter: &mut Emitter, entry_file: &str) {
    emitter.instruction("stp x29, x30, [sp, #-32]!");                           // preserve frame linkage
    emitter.instruction("mov x29, sp");                                         // establish the reader frame
    emitter.instruction("str x0, [sp, #16]");                                   // keep the record
    emitter.instruction("ldr x9, [x0, #16]");                                   // the suspended invoker frame
    emitter.instruction(&format!("ldur x0, [x9, #-{INVOKER_ARG_ARRAY_OFFSET}]")); // its boxed argument array
    emitter.instruction("ldr x0, [x0, #8]");                                    // the container itself
    emitter.instruction("str x0, [sp, #24]");                                   // keep it across the allocation
    emitter.instruction("mov x0, #4");                                          // initial capacity
    emitter.instruction("mov x1, #8");                                          // eight-byte boxed Mixed elements
    emitter.instruction("bl __rt_array_new");                                   // the frame's own argument list
    emit_array_value_type_stamp(emitter, "x0", &PhpType::Mixed);
    emitter.instruction("ldr x1, [sp, #24]");                                   // the argument container
    emitter.instruction("mov x2, #0");                                          // from its first value
    emitter.instruction("bl __rt_backtrace_append_tail");                       // box and append every argument
    emitter.instruction("str x0, [sp, #24]");                                   // the frame's `args`
    emitter.instruction("ldr x10, [sp, #16]");                                  // reload the record
    emitter.instruction("ldr x9, [x10, #16]");                                  // the suspended invoker frame
    emitter.instruction(&format!("ldur x9, [x9, #-{INVOKER_DESCRIPTOR_OFFSET}]")); // the callee's descriptor
    emitter.instruction(&format!("ldr x9, [x9, #{CALLABLE_DESC_INVOCATION_OFFSET}]")); // its invocation record
    emitter.instruction(&format!("ldr x2, [x9, #{CALLABLE_INVOCATION_FRAME_INFO_OFFSET}]")); // function, class and call type
    emitter.instruction("ldp x1, x0, [x10, #32]");                              // the caller's line and file descriptor
    emitter.instruction("cbnz x0, 1f");                                         // the caller published its file
    abi::emit_symbol_address(emitter, "x0", entry_file);
    emitter.label("1");
    emitter.instruction("mov x3, #0");                                          // a Throwable's trace names no object
    emitter.instruction("ldr x4, [sp, #24]");                                   // the argument array
    emitter.instruction("bl __rt_backtrace_frame_hash");                        // build the owned boxed frame
    emitter.instruction("ldp x29, x30, [sp], #32");                             // restore frame linkage
    emitter.instruction("ret");                                                 // return the frame
}

/// x86_64 frame reader; see [`emit_reader_aarch64`]. The record arrives in `rdi`.
fn emit_reader_x86_64(emitter: &mut Emitter, entry_file: &str) {
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the reader frame
    emitter.instruction("sub rsp, 16");                                         // the record and the argument array
    emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                        // keep the record
    emitter.instruction("mov r9, QWORD PTR [rdi + 16]");                        // the suspended invoker frame
    emitter.instruction(&format!("mov rax, QWORD PTR [r9 - {INVOKER_ARG_ARRAY_OFFSET}]")); // its boxed argument array
    emitter.instruction("mov rax, QWORD PTR [rax + 8]");                        // the container itself
    emitter.instruction("mov QWORD PTR [rbp - 16], rax");                       // keep it across the allocation
    emitter.instruction("mov rdi, 4");                                          // initial capacity
    emitter.instruction("mov rsi, 8");                                          // eight-byte boxed Mixed elements
    emitter.instruction("call __rt_array_new");                                 // the frame's own argument list
    emit_array_value_type_stamp(emitter, "rax", &PhpType::Mixed);
    emitter.instruction("mov rdi, rax");                                        // append to it
    emitter.instruction("mov rsi, QWORD PTR [rbp - 16]");                       // the argument container
    emitter.instruction("xor edx, edx");                                        // from its first value
    emitter.instruction("call __rt_backtrace_append_tail");                     // box and append every argument
    emitter.instruction("mov QWORD PTR [rbp - 16], rax");                       // the frame's `args`
    emitter.instruction("mov r10, QWORD PTR [rbp - 8]");                        // reload the record
    emitter.instruction("mov r9, QWORD PTR [r10 + 16]");                        // the suspended invoker frame
    emitter.instruction(&format!("mov r9, QWORD PTR [r9 - {INVOKER_DESCRIPTOR_OFFSET}]")); // the callee's descriptor
    emitter.instruction(&format!("mov r9, QWORD PTR [r9 + {CALLABLE_DESC_INVOCATION_OFFSET}]")); // its invocation record
    emitter.instruction(&format!("mov rdx, QWORD PTR [r9 + {CALLABLE_INVOCATION_FRAME_INFO_OFFSET}]")); // function, class and call type
    emitter.instruction("mov rsi, QWORD PTR [r10 + 32]");                       // the caller's line
    emitter.instruction("mov rdi, QWORD PTR [r10 + 40]");                       // the caller's file descriptor
    emitter.instruction("test rdi, rdi");                                       // did the caller publish its file?
    emitter.instruction("jnz 1f");                                              // use it
    abi::emit_symbol_address(emitter, "rdi", entry_file);
    emitter.label("1");
    emitter.instruction("xor ecx, ecx");                                        // a Throwable's trace names no object
    emitter.instruction("mov r8, QWORD PTR [rbp - 16]");                        // the argument array
    emitter.instruction("call __rt_backtrace_frame_hash");                      // build the owned boxed frame
    emitter.instruction("mov rsp, rbp");                                        // drop the reader slots
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return the frame
}
