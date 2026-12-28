//! Purpose:
//! Stamps where php says an Error raised by the engine or an internal function was created: the
//! file and line of the statement that reached it, and the frames live there.
//!
//! Called from:
//! - `crate::codegen_support::sentinels::emit_throwable_engine_origin()` at every raise that builds
//!   its Throwable outside a `new` (runtime routines and codegen guards).
//! - `crate::codegen_support::runtime::emitters` through `exceptions`.
//!
//! Key details:
//! - The origin is the site published in `_php_site`; a raise with no published site keeps line 0.
//! - Frames are recorded only when the program published a trace renderer: in any other module the
//!   frame readers print instead of building a frame.
//! - Takes and returns the Throwable in the integer result register, aligns its own stack, and
//!   clobbers every other caller-saved register.

use crate::codegen_support::{abi, emit::Emitter, platform::Arch, sentinels};

/// Label of the routine that stamps an engine-raised Throwable's file, line and trace.
pub(crate) const ENGINE_ORIGIN_LABEL: &str = "__rt_throwable_engine_origin";

/// Emits `__rt_throwable_engine_origin(throwable) -> throwable` for the active target.
pub(crate) fn emit_throwable_engine_origin(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: throwable_engine_origin ---");
    emitter.label_global(ENGINE_ORIGIN_LABEL);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("stp x29, x30, [sp, #-32]!");                   // save the linkage and reserve the object slot
            emitter.instruction("mov x29, sp");                                 // establish the helper frame pointer
            emitter.instruction("str x0, [sp, #16]");                           // keep the Throwable across the capture
            sentinels::emit_throwable_creation_line_from_call_site(emitter, "x0");
            abi::emit_load_symbol_to_reg(emitter, "x9", "_throwable_trace_string_fn", 0);
            emitter.instruction("cbz x9, __rt_throwable_engine_origin_done");   // this program records no trace
            emitter.instruction("bl __rt_throwable_capture_trace");             // record the frames live at the raise
            emitter.label("__rt_throwable_engine_origin_done");
            emitter.instruction("ldr x0, [sp, #16]");                           // hand the Throwable back
            emitter.instruction("ldp x29, x30, [sp], #32");                     // restore the linkage
            emitter.instruction("ret");                                         // return to the raise
        }
        Arch::X86_64 => {
            emitter.instruction("push rbp");                                    // save the caller frame pointer
            emitter.instruction("mov rbp, rsp");                                // establish the helper frame pointer
            emitter.instruction("sub rsp, 16");                                 // reserve the object slot
            emitter.instruction("and rsp, -16");                                // align whatever the raise's own stack depth
            emitter.instruction("mov QWORD PTR [rbp - 8], rax");                // keep the Throwable across the capture
            sentinels::emit_throwable_creation_line_from_call_site(emitter, "rax");
            abi::emit_load_symbol_to_reg(emitter, "r10", "_throwable_trace_string_fn", 0);
            emitter.instruction("test r10, r10");                               // does this program record traces?
            emitter.instruction("jz __rt_throwable_engine_origin_done");        // no
            emitter.instruction("call __rt_throwable_capture_trace");           // record the frames live at the raise
            emitter.label("__rt_throwable_engine_origin_done");
            emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                // hand the Throwable back
            emitter.instruction("mov rsp, rbp");                                // drop the object slot
            emitter.instruction("pop rbp");                                     // restore the caller frame pointer
            emitter.instruction("ret");                                         // return to the raise
        }
    }
}
