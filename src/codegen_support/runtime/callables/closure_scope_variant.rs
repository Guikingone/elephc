//! Purpose:
//! Emits `__rt_closure_scope_variant`, which finds the native closure entry compiled for one
//! lexical scope.
//!
//! Called from:
//! - `Closure::bind` / `bindTo` sites lowered by `crate::codegen::lower_inst::closure_binding`.
//!
//! Key details:
//! - Input: the source descriptor and the requested class id (-1 for global scope). Output: the
//!   variant's static descriptor, or zero when the closure has none for that scope.
//! - The family table is the eighth word of the descriptor's invocation record and holds
//!   `count, (class id, descriptor)*`; it is immutable data, so the helper keeps no state.
//! - Leaf routine: no calls, no stack.

use crate::codegen_support::callable_descriptor::{
    CALLABLE_DESC_INVOCATION_OFFSET, CALLABLE_DESC_KIND_CLOSURE,
};
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Byte offset of the family table pointer inside an invocation record.
const FAMILY_OFFSET: usize = 56;

/// Emits the `__rt_closure_scope_variant` runtime helper for the active target.
pub(crate) fn emit_closure_scope_variant(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: closure scope variant ---");
    emitter.label_global("__rt_closure_scope_variant");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("ldr x9, [x0]");                                // x9 = descriptor kind
            emitter.instruction(&format!("cmp x9, #{CALLABLE_DESC_KIND_CLOSURE}")); // only closures have scope variants
            emitter.instruction("b.ne __rt_closure_scope_variant_none");        // any other callable is bound as it is
            emitter.instruction(&format!("ldr x9, [x0, #{CALLABLE_DESC_INVOCATION_OFFSET}]")); // x9 = invocation record
            emitter.instruction("cbz x9, __rt_closure_scope_variant_none");     // no record, no family
            emitter.instruction(&format!("ldr x9, [x9, #{FAMILY_OFFSET}]"));    // x9 = family table
            emitter.instruction("cbz x9, __rt_closure_scope_variant_none");     // a closure without variants
            emitter.instruction("ldr x10, [x9], #8");                           // x10 = row count, x9 = first row
            emitter.label("__rt_closure_scope_variant_row");
            emitter.instruction("cbz x10, __rt_closure_scope_variant_none");    // every row was another class
            emitter.instruction("ldr x11, [x9], #16");                          // x11 = this row's class id
            emitter.instruction("sub x10, x10, #1");                            // one row fewer to read
            emitter.instruction("cmp x11, x1");                                 // the requested scope?
            emitter.instruction("b.ne __rt_closure_scope_variant_row");         // no: next row
            emitter.instruction("ldur x0, [x9, #-8]");                          // yes: its static descriptor
            emitter.instruction("ret");                                         // hand it back
            emitter.label("__rt_closure_scope_variant_none");
            emitter.instruction("mov x0, #0");                                  // no entry for this scope
            emitter.instruction("ret");                                         // the site binds plainly
        }
        Arch::X86_64 => {
            emitter.instruction(&format!("cmp QWORD PTR [rdi], {CALLABLE_DESC_KIND_CLOSURE}")); // only closures have scope variants
            emitter.instruction("jne __rt_closure_scope_variant_none");         // any other callable is bound as it is
            emitter.instruction(&format!("mov rax, QWORD PTR [rdi + {CALLABLE_DESC_INVOCATION_OFFSET}]")); // rax = invocation record
            emitter.instruction("test rax, rax");                               // is there a record?
            emitter.instruction("jz __rt_closure_scope_variant_none");          // no record, no family
            emitter.instruction(&format!("mov rax, QWORD PTR [rax + {FAMILY_OFFSET}]")); // rax = family table
            emitter.instruction("test rax, rax");                               // does the closure have variants?
            emitter.instruction("jz __rt_closure_scope_variant_none");          // a closure without variants
            emitter.instruction("mov rcx, QWORD PTR [rax]");                    // rcx = row count
            emitter.instruction("add rax, 8");                                  // rax = first row
            emitter.label("__rt_closure_scope_variant_row");
            emitter.instruction("test rcx, rcx");                               // any row left?
            emitter.instruction("jz __rt_closure_scope_variant_none");          // every row was another class
            emitter.instruction("cmp QWORD PTR [rax], rsi");                    // the requested scope?
            emitter.instruction("je __rt_closure_scope_variant_hit");           // yes
            emitter.instruction("add rax, 16");                                 // no: next row
            emitter.instruction("dec rcx");                                     // one row fewer to read
            emitter.instruction("jmp __rt_closure_scope_variant_row");          // keep reading
            emitter.label("__rt_closure_scope_variant_hit");
            emitter.instruction("mov rax, QWORD PTR [rax + 8]");                // the row's static descriptor
            emitter.instruction("ret");                                         // hand it back
            emitter.label("__rt_closure_scope_variant_none");
            emitter.instruction("xor eax, eax");                                // no entry for this scope
            emitter.instruction("ret");                                         // the site binds plainly
        }
    }
}
