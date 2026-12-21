//! Purpose:
//! Emits the `__rt_php_input` runtime helper: backs `file_get_contents('php://input')`
//! in `--web` builds by copying the captured HTTP request body into an owned PHP
//! string. Mirrors the `__rt_stdout_write` web-gating discipline.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::io`.
//! - The EIR lowering of a literal `file_get_contents("php://input")` calls this label.
//!
//! Key details:
//! - The result follows the `box_owned_string_or_false_result` convention: a string
//!   pointer/length in `x1`/`x2` (AArch64) or `rax`/`rdx` (x86_64); a null pointer
//!   boxes to PHP `false`.
//! - In a `--web` build it reads the body via the bridge getters `elephc_web_body_ptr`
//!   / `elephc_web_body_len` and copies it with `__rt_ptr_read_string` (always emitted
//!   under `--web` because the web prelude's $_POST path uses `ptr_read_string`). In a
//!   non-web build it returns a null pointer (→ `false`) and never references the
//!   web-only bridge symbols, so non-web binaries link without them.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Emits the `__rt_php_input` runtime helper for the active target.
///
/// When `web` is true, returns the captured request body as an owned PHP string
/// (an empty body is a one-byte allocation with length 0, i.e. `""`, as php answers). When `web` is
/// false, returns a null pointer so `file_get_contents('php://input')` boxes to
/// `false` in a non-web binary without referencing the bridge.
pub fn emit_php_input(emitter: &mut Emitter, web: bool) {
    if emitter.target.arch == Arch::X86_64 {
        emit_php_input_x86_64(emitter, web);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: php_input (file_get_contents('php://input')) ---");
    emitter.label_global("__rt_php_input");

    emitter.instruction("sub sp, sp, #16");                                     // frame: save the return address and spill the body length across calls
    emitter.instruction("str x30, [sp]");                                       // preserve the caller return address before the nested helper calls

    if web {
        emitter.bl_c("elephc_web_body_len");                                    // x0 = request body length (i64) from the bridge
        emitter.instruction("cbnz x0, __rt_php_input_nonempty");                // a non-empty body takes the copying path below
        // -- a body-less request reads as the empty string, never false --
        emitter.instruction("mov x0, #1");                                      // allocate one byte so the empty string has a non-null pointer
        emitter.instruction("bl __rt_heap_alloc");                              // allocate the owned payload storage on the elephc heap
        emitter.instruction("mov x3, #1");                                      // heap kind 1 = owned elephc string payload
        emitter.instruction("str x3, [x0, #-8]");                               // stamp the allocation as a string
        emitter.instruction("mov x1, x0");                                      // x1 = non-null payload pointer (null would box to false)
        emitter.instruction("mov x2, #0");                                      // zero byte length: the empty string
        emitter.instruction("b __rt_php_input_done");                           // skip the copy path
        emitter.label("__rt_php_input_nonempty");
        emitter.instruction("str x0, [sp, #8]");                                // spill the length across the body-pointer call
        emitter.bl_c("elephc_web_body_ptr");                                    // x0 = pointer to the request body bytes from the bridge
        emitter.instruction("ldr x1, [sp, #8]");                                // reload the body length into the ptr_read_string length argument
        emitter.instruction("bl __rt_ptr_read_string");                         // copy the body into an owned PHP string (x1=ptr, x2=len out)
        emitter.label("__rt_php_input_done");
    } else {
        emitter.instruction("mov x1, #0");                                      // non-web: null string pointer so the caller boxes PHP false
    }

    emitter.instruction("ldr x30, [sp]");                                       // restore the caller return address
    emitter.instruction("add sp, sp, #16");                                     // release the helper frame
    emitter.instruction("ret");                                                 // return to the caller
}

/// Emits the x86_64 Linux variant of `__rt_php_input`.
fn emit_php_input_x86_64(emitter: &mut Emitter, web: bool) {
    emitter.blank();
    emitter.comment("--- runtime: php_input (file_get_contents('php://input')) ---");
    emitter.label_global("__rt_php_input");

    emitter.instruction("push rbp");                                            // preserve the caller frame pointer before any nested helper calls
    emitter.instruction("mov rbp, rsp");                                        // establish a stable frame base for the helper
    emitter.instruction("sub rsp, 16");                                         // reserve an aligned spill slot for the body length

    if web {
        emitter.bl_c("elephc_web_body_len");                                    // rax = request body length (i64) from the bridge
        emitter.instruction("test rax, rax");                                   // is the request body empty?
        emitter.instruction("jnz __rt_php_input_nonempty_x86");                 // a non-empty body takes the copying path below
        // -- a body-less request reads as the empty string, never false --
        emitter.instruction("mov eax, 1");                                      // allocate one byte so the empty string has a non-null pointer
        emitter.instruction("call __rt_heap_alloc");                            // allocate the owned payload storage on the elephc heap
        let kind_instr = format!("mov r10, 0x{:x}", crate::codegen_support::sentinels::x86_64_heap_kind_word(1));
        emitter.instruction(&kind_instr);                                       // materialize the x86_64 owned-string heap kind word
        emitter.instruction("mov QWORD PTR [rax - 8], r10");                    // stamp the allocation as a string
        emitter.instruction("xor edx, edx");                                    // zero byte length: the empty string
        emitter.instruction("jmp __rt_php_input_done_x86");                     // skip the copy path
        emitter.label("__rt_php_input_nonempty_x86");
        emitter.instruction("mov QWORD PTR [rbp - 8], rax");                    // spill the length across the body-pointer call
        emitter.bl_c("elephc_web_body_ptr");                                    // rax = pointer to the request body bytes from the bridge
        emitter.instruction("mov rdx, QWORD PTR [rbp - 8]");                    // reload the body length into the ptr_read_string length argument
        emitter.instruction("call __rt_ptr_read_string");                       // copy the body into an owned PHP string (rax=ptr, rdx=len out)
        emitter.label("__rt_php_input_done_x86");
    } else {
        emitter.instruction("xor eax, eax");                                    // non-web: null string pointer so the caller boxes PHP false
    }

    emitter.instruction("add rsp, 16");                                         // release the aligned spill slot
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return to the caller
}
