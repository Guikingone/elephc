//! Purpose:
//! Emits `__rt_mixed_cast_string_persisted`, the string cast of a boxed value whose result is
//! always owned by the caller.
//!
//! Called from:
//! - `crate::codegen_support::runtime::reference_cells::emit_reference_cells()`.
//! - `coerce_ref_cell_store_value` (EIR codegen) when a boxed value enters a `string` cell.
//!
//! Key details:
//! - `__rt_mixed_cast_string` answers a scalar in the shared concat scratch and a string or an
//!   object in a fresh persisted block; only the scalar results are copied here.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Emits `__rt_mixed_cast_string_persisted`: `__rt_mixed_cast_string` whose result is always owned.
///
/// Input: the boxed source (aarch64 `x0`, x86_64 `rax`). Output: string pointer and length in the
/// target's string result registers. A string or object payload already comes back as a fresh
/// persisted copy; an int, float or bool formats into the shared concat scratch, which the
/// next formatted value overwrites, so those tags are persisted here before a cell keeps them.
pub(super) fn emit(emitter: &mut Emitter) {
    emitter.blank();
    emitter.label_global("__rt_mixed_cast_string_persisted");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("stp x29, x30, [sp, #-32]!");                   // preserve linkage and reserve the box and tag slots
            emitter.instruction("mov x29, sp");                                 // establish the helper frame
            emitter.instruction("str x0, [sp, #16]");                           // keep the boxed source
            abi::emit_call_label(emitter, "__rt_mixed_unbox");                  // expose the source runtime tag
            emitter.instruction("str x0, [sp, #24]");                           // keep the source tag
            emitter.instruction("ldr x0, [sp, #16]");                           // reload the boxed source
            abi::emit_call_label(emitter, "__rt_mixed_cast_string");            // cast to string (borrowed scratch for scalars)
            emitter.instruction("ldr x9, [sp, #24]");                           // reload the source tag
            emitter.instruction("cmp x9, #1");                                  // did a string payload come back persisted already?
            emitter.instruction("b.eq __rt_mcso_done");                         // string results are owned
            emitter.instruction("cmp x9, #6");                                  // did an object payload come back persisted already?
            emitter.instruction("b.eq __rt_mcso_done");                         // object results are owned
            abi::emit_call_label(emitter, "__rt_str_persist");                  // copy the scratch-backed text into an owned string
            emitter.label("__rt_mcso_done");
            emitter.instruction("ldp x29, x30, [sp], #32");                     // restore linkage and release the frame
            abi::emit_return(emitter);
        }
        Arch::X86_64 => {
            emitter.instruction("push rbp");                                    // preserve the caller frame pointer
            emitter.instruction("mov rbp, rsp");                                // establish the helper frame
            emitter.instruction("sub rsp, 16");                                 // reserve the box and tag slots
            emitter.instruction("mov QWORD PTR [rbp - 8], rax");                // keep the boxed source
            abi::emit_call_label(emitter, "__rt_mixed_unbox");                  // expose the source runtime tag in rax
            emitter.instruction("mov QWORD PTR [rbp - 16], rax");               // keep the source tag
            emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                // reload the boxed source
            abi::emit_call_label(emitter, "__rt_mixed_cast_string");            // cast to string (borrowed scratch for scalars)
            emitter.instruction("mov r10, QWORD PTR [rbp - 16]");               // reload the source tag
            emitter.instruction("cmp r10, 1");                                  // did a string payload come back persisted already?
            emitter.instruction("je __rt_mcso_done");                           // string results are owned
            emitter.instruction("cmp r10, 6");                                  // did an object payload come back persisted already?
            emitter.instruction("je __rt_mcso_done");                           // object results are owned
            abi::emit_call_label(emitter, "__rt_str_persist");                  // copy the scratch-backed text into an owned string
            emitter.label("__rt_mcso_done");
            emitter.instruction("mov rsp, rbp");                                // release the helper frame
            emitter.instruction("pop rbp");                                     // restore the caller frame pointer
            abi::emit_return(emitter);
        }
    }
}
