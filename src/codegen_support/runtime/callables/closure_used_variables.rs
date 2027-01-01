//! Purpose:
//! Emits the `__rt_closure_used_variables` runtime helper: the variables a closure captured, as
//! the array `ReflectionFunction::getClosureUsedVariables()` and `getStaticVariables()` return.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()`, for `Op::ReflClosureUses`.
//!
//! Key details:
//! - The descriptor's environment record names each capture and its storage; the values live in
//!   the 16-byte runtime slots after the static header.
//! - The bound `$this` is captured under that name and is left out, as in php; so is a
//!   compiler-made capture (`__elephc…`, such as a generator's called class).
//! - A by-reference capture that another variable still shares is listed as a reference, through
//!   the marker `[&$x]` stores. php unwraps a reference with a single owner, so does this.

use crate::codegen_support::callable_descriptor::{
    CALLABLE_BINDING_TAG_TAGGED_SCALAR, CALLABLE_DESC_ENVIRONMENT_OFFSET,
    CALLABLE_DESC_RUNTIME_CAPTURE_OFFSET,
};
use crate::codegen_support::callable_invoker_args::{
    ARRAY_LOCAL_REF_CELL_TAG, INVOKER_ARG_TAGGED_SCALAR_SOURCE,
};
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Emits `__rt_closure_used_variables` for the active target.
///
/// Input: `x0`/`rax` = a callable descriptor, or 0. Output: `x0`/`rax` = an owned hash from
/// variable name to boxed value, in declaration order.
pub(crate) fn emit_closure_used_variables(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: closure used variables ---");
    emitter.label_global("__rt_closure_used_variables");
    match emitter.target.arch {
        Arch::AArch64 => emit_aarch64(emitter),
        Arch::X86_64 => emit_x86_64(emitter),
    }
}

/// Emits the AArch64 body.
fn emit_aarch64(emitter: &mut Emitter) {
    let env = CALLABLE_DESC_ENVIRONMENT_OFFSET;
    let capture = CALLABLE_DESC_RUNTIME_CAPTURE_OFFSET;
    let scalar = CALLABLE_BINDING_TAG_TAGGED_SCALAR;
    let marker = ARRAY_LOCAL_REF_CELL_TAG;
    let marker_scalar = INVOKER_ARG_TAGGED_SCALAR_SOURCE;
    emitter.instruction("sub sp, sp, #64");                                     // reserve descriptor, result, index and row slots
    emitter.instruction("stp x29, x30, [sp, #48]");                             // save frame pointer and return address across helper calls
    emitter.instruction("add x29, sp, #48");                                    // establish the helper frame
    emitter.instruction("str x0, [sp, #0]");                                    // save the closure descriptor
    emitter.instruction("mov x0, #4");                                          // most closures capture a handful of variables
    emitter.instruction("mov x1, #7");                                          // every entry owns a boxed Mixed value
    emitter.instruction("bl __rt_hash_new");                                    // x0 = the result, empty for a value without captures
    emitter.instruction("str x0, [sp, #8]");                                    // save the result table
    emitter.instruction("str xzr, [sp, #16]");                                  // start with the first capture
    emitter.label("__rt_closure_used_variables_loop");
    emitter.instruction("ldr x9, [sp, #0]");                                    // reload the closure descriptor
    emitter.instruction("cbz x9, __rt_closure_used_variables_done");            // no descriptor, no captures
    emitter.instruction(&format!("ldr x10, [x9, #{env}]"));                     // x10 = environment record
    emitter.instruction("cbz x10, __rt_closure_used_variables_done");           // a closure without environment captures nothing
    emitter.instruction("ldr x11, [x10]");                                      // x11 = capture count
    emitter.instruction("ldr x12, [x10, #16]");                                 // x12 = capture binding table
    emitter.instruction("cbz x12, __rt_closure_used_variables_done");           // unnamed captures are not PHP variables
    emitter.instruction("ldr x13, [sp, #16]");                                  // reload the capture index
    emitter.instruction("cmp x13, x11");                                        // has every capture been listed?
    emitter.instruction("b.hs __rt_closure_used_variables_done");               // return the table
    emitter.instruction("add x14, x12, x13, lsl #5");                           // x14 = this capture's 32-byte binding row
    emitter.instruction("str x14, [sp, #24]");                                  // keep the row for the key
    // -- the implicit `$this` is not a `use` variable --
    emitter.instruction("ldr x15, [x14, #8]");                                  // capture name length
    emitter.instruction("cmp x15, #4");                                         // `this` is four bytes
    emitter.instruction("b.ne __rt_closure_used_variables_long");               // any other length is not the receiver
    emitter.instruction("ldr x15, [x14]");                                      // capture name bytes
    emitter.instruction("ldr w15, [x15]");                                      // the name as one word
    emitter.instruction("movz w16, #0x6874");                                   // low half of "this", little-endian
    emitter.instruction("movk w16, #0x7369, lsl #16");                          // high half of "this", little-endian
    emitter.instruction("cmp w15, w16");                                        // is it the bound receiver?
    emitter.instruction("b.eq __rt_closure_used_variables_next");               // `getClosureThis()` answers that one
    emitter.instruction("b __rt_closure_used_variables_listed");                // another four-byte name
    emitter.label("__rt_closure_used_variables_long");
    emitter.instruction("cmp x15, #8");                                         // can it carry the compiler's prefix?
    emitter.instruction("b.lo __rt_closure_used_variables_listed");             // a shorter name is a PHP variable
    emitter.instruction("ldr x15, [x14]");                                      // capture name bytes
    emitter.instruction("ldr x15, [x15]");                                      // its first eight bytes
    emitter.instruction("movz x16, #0x5f5f");                                   // `__elephc`, little-endian, bits 0 to 15
    emitter.instruction("movk x16, #0x6c65, lsl #16");                          // bits 16 to 31
    emitter.instruction("movk x16, #0x7065, lsl #32");                          // bits 32 to 47
    emitter.instruction("movk x16, #0x6368, lsl #48");                          // bits 48 to 63
    emitter.instruction("cmp x15, x16");                                        // a compiler-made capture?
    emitter.instruction("b.eq __rt_closure_used_variables_next");               // php knows nothing of it
    emitter.label("__rt_closure_used_variables_listed");
    emitter.instruction("add x15, x9, x13, lsl #4");                            // one 16-byte slot per capture
    emitter.instruction(&format!("add x15, x15, #{capture}"));                  // x15 = the capture's storage, past the static header
    emitter.instruction("ldr x16, [x14, #24]");                                 // captured by reference?
    emitter.instruction("cbz x16, __rt_closure_used_variables_load");           // a by-value capture keeps its value in the slot
    // -- a reference another variable still shares stays a reference --
    emitter.instruction("ldr x0, [x15]");                                       // the slot holds the reference's storage
    emitter.instruction("str x0, [sp, #32]");                                   // keep it across the owner lookup
    emitter.instruction("bl __rt_reference_cell_shared_owner");                 // x0 = the managed cell, 0 for storage nobody counts
    emitter.instruction("cbz x0, __rt_closure_used_variables_cell");            // read uncounted storage by value
    emitter.instruction("ldr w9, [x0, #-12]");                                  // the cell's owner count
    emitter.instruction("cmp w9, #1");                                          // does only the closure still hold it?
    emitter.instruction("b.ls __rt_closure_used_variables_cell");               // php unwraps a reference nobody else shares
    emitter.instruction("ldr x0, [sp, #32]");                                   // the shared reference storage
    emitter.instruction("bl __rt_ref_cell_incref");                             // the listed entry is one more owner
    emitter.instruction("mov x1, x0");                                          // marker payload = the reference storage
    emitter.instruction("ldr x14, [sp, #24]");                                  // reload the binding row
    emitter.instruction("ldr x2, [x14, #16]");                                  // the storage's payload tag
    emitter.instruction(&format!("mov x9, #{marker_scalar}"));                  // how a marker names inline nullable-integer storage
    emitter.instruction(&format!("cmp x2, #{scalar}"));                         // is it an inline scalar pair?
    emitter.instruction("csel x2, x9, x2, eq");                                 // translate the binding tag to the marker's
    emitter.instruction(&format!("mov x0, #{marker}"));                         // an array element owning a share of a reference
    emitter.instruction("bl __rt_mixed_from_value");                            // x0 = the boxed reference marker
    emitter.instruction("b __rt_closure_used_variables_store");                 // list it
    emitter.label("__rt_closure_used_variables_cell");
    emitter.instruction("ldr x15, [sp, #32]");                                  // read the value through the reference
    emitter.instruction("ldr x14, [sp, #24]");                                  // reload the binding row
    // -- box a copy of the value --
    emitter.label("__rt_closure_used_variables_load");
    emitter.instruction("ldr x0, [x14, #16]");                                  // x0 = the storage's binding tag
    emitter.instruction("ldp x1, x2, [x15]");                                   // x1, x2 = its payload words
    emitter.instruction(&format!("cmp x0, #{scalar}"));                         // an inline scalar pair?
    emitter.instruction("b.eq __rt_closure_used_variables_pair");               // its second word is the runtime tag
    emitter.instruction("cmp x0, #7");                                          // a boxed Mixed value?
    emitter.instruction("b.eq __rt_closure_used_variables_boxed");              // copy what the box holds
    emitter.instruction("cmp x0, #12");                                         // an erased iterable?
    emitter.instruction("b.eq __rt_closure_used_variables_iterable");           // its heap kind tells arrays from objects
    emitter.instruction("cmp x0, #11");                                         // does the tag name a PHP value?
    emitter.instruction("b.lo __rt_closure_used_variables_box");                // box it as it is
    emitter.instruction("mov x0, #8");                                          // compiler-only storage has no PHP value
    emitter.instruction("b __rt_closure_used_variables_box");                   // list it as null
    emitter.label("__rt_closure_used_variables_pair");
    emitter.instruction("mov x0, x2");                                          // x0 = the pair's runtime tag
    emitter.instruction("mov x2, xzr");                                         // a scalar has no high word
    emitter.instruction("b __rt_closure_used_variables_box");                   // box it
    emitter.label("__rt_closure_used_variables_iterable");
    emitter.instruction("cbz x1, __rt_closure_used_variables_null");            // missing storage reads as null
    emitter.instruction("ldrb w0, [x1, #-8]");                                  // heap kind: 2 array, 3 hash, 4 object
    emitter.instruction("add x0, x0, #2");                                      // the matching runtime tags are 4, 5 and 6
    emitter.instruction("b __rt_closure_used_variables_box");                   // box it
    emitter.label("__rt_closure_used_variables_null");
    emitter.instruction("mov x0, #8");                                          // runtime tag 8 = null
    emitter.instruction("b __rt_closure_used_variables_box");                   // box it
    emitter.label("__rt_closure_used_variables_boxed");
    emitter.instruction("mov x0, x1");                                          // the captured box
    emitter.instruction("bl __rt_mixed_unbox");                                 // x0 = tag, x1 and x2 = payload
    emitter.label("__rt_closure_used_variables_box");
    emitter.instruction("bl __rt_mixed_from_value");                            // x0 = a fresh box owning a copy of the value
    emitter.label("__rt_closure_used_variables_store");
    emitter.instruction("mov x3, x0");                                          // value = the box, whose ownership moves to the table
    emitter.instruction("mov x4, xzr");                                         // a box has no high word
    emitter.instruction("mov x5, #7");                                          // runtime tag 7 = boxed Mixed
    emitter.instruction("ldr x14, [sp, #24]");                                  // reload the binding row
    emitter.instruction("ldp x1, x2, [x14]");                                   // key = the variable's name
    emitter.instruction("ldr x0, [sp, #8]");                                    // the result table
    emitter.instruction("bl __rt_hash_set");                                    // append the variable
    emitter.instruction("str x0, [sp, #8]");                                    // growth may have moved the table
    emitter.label("__rt_closure_used_variables_next");
    emitter.instruction("ldr x13, [sp, #16]");                                  // reload the capture index
    emitter.instruction("add x13, x13, #1");                                    // next capture
    emitter.instruction("str x13, [sp, #16]");                                  // save it across the helper calls
    emitter.instruction("b __rt_closure_used_variables_loop");                  // keep listing
    emitter.label("__rt_closure_used_variables_done");
    emitter.instruction("ldr x0, [sp, #8]");                                    // return the owned table
    emitter.instruction("ldp x29, x30, [sp, #48]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #64");                                     // release the helper frame
    emitter.instruction("ret");                                                 // x0 = array<string, mixed>
}

/// Emits the x86_64 body (mirror of the AArch64 path).
fn emit_x86_64(emitter: &mut Emitter) {
    let env = CALLABLE_DESC_ENVIRONMENT_OFFSET;
    let capture = CALLABLE_DESC_RUNTIME_CAPTURE_OFFSET;
    let scalar = CALLABLE_BINDING_TAG_TAGGED_SCALAR;
    let marker = ARRAY_LOCAL_REF_CELL_TAG;
    let marker_scalar = INVOKER_ARG_TAGGED_SCALAR_SOURCE;
    emitter.instruction("push rbp");                                            // save the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("sub rsp, 48");                                         // reserve descriptor, result, index, row and storage slots
    emitter.instruction("mov QWORD PTR [rbp - 8], rax");                        // save the closure descriptor
    emitter.instruction("mov edi, 4");                                          // most closures capture a handful of variables
    emitter.instruction("mov esi, 7");                                          // every entry owns a boxed Mixed value
    emitter.instruction("call __rt_hash_new");                                  // rax = the result, empty for a value without captures
    emitter.instruction("mov QWORD PTR [rbp - 16], rax");                       // save the result table
    emitter.instruction("mov QWORD PTR [rbp - 24], 0");                         // start with the first capture
    emitter.label("__rt_closure_used_variables_loop");
    emitter.instruction("mov r9, QWORD PTR [rbp - 8]");                         // reload the closure descriptor
    emitter.instruction("test r9, r9");                                         // is there a descriptor?
    emitter.instruction("jz __rt_closure_used_variables_done");                 // no descriptor, no captures
    emitter.instruction(&format!("mov r10, QWORD PTR [r9 + {env}]"));           // r10 = environment record
    emitter.instruction("test r10, r10");                                       // does it have one?
    emitter.instruction("jz __rt_closure_used_variables_done");                 // a closure without environment captures nothing
    emitter.instruction("mov r11, QWORD PTR [r10 + 16]");                       // r11 = capture binding table
    emitter.instruction("test r11, r11");                                       // are the captures named?
    emitter.instruction("jz __rt_closure_used_variables_done");                 // unnamed captures are not PHP variables
    emitter.instruction("mov rcx, QWORD PTR [rbp - 24]");                       // reload the capture index
    emitter.instruction("cmp rcx, QWORD PTR [r10]");                            // has every capture been listed?
    emitter.instruction("jae __rt_closure_used_variables_done");                // return the table
    emitter.instruction("mov r8, rcx");                                         // copy the capture index
    emitter.instruction("shl r8, 5");                                           // 32 bytes per binding row
    emitter.instruction("add r8, r11");                                         // r8 = this capture's binding row
    emitter.instruction("mov QWORD PTR [rbp - 32], r8");                        // keep the row for the key
    // -- the implicit `$this` is not a `use` variable --
    emitter.instruction("cmp QWORD PTR [r8 + 8], 4");                           // `this` is four bytes
    emitter.instruction("jne __rt_closure_used_variables_long");                // any other length is not the receiver
    emitter.instruction("mov rsi, QWORD PTR [r8]");                             // capture name bytes
    emitter.instruction("cmp DWORD PTR [rsi], 0x73696874");                     // is it the bound receiver?
    emitter.instruction("je __rt_closure_used_variables_next");                 // `getClosureThis()` answers that one
    emitter.instruction("jmp __rt_closure_used_variables_listed");              // another four-byte name
    emitter.label("__rt_closure_used_variables_long");
    emitter.instruction("cmp QWORD PTR [r8 + 8], 8");                           // can it carry the compiler's prefix?
    emitter.instruction("jb __rt_closure_used_variables_listed");               // a shorter name is a PHP variable
    emitter.instruction("mov rsi, QWORD PTR [r8]");                             // capture name bytes
    emitter.instruction("movabs rax, 0x636870656c655f5f");                      // `__elephc`, little-endian
    emitter.instruction("cmp QWORD PTR [rsi], rax");                            // a compiler-made capture?
    emitter.instruction("je __rt_closure_used_variables_next");                 // php knows nothing of it
    emitter.label("__rt_closure_used_variables_listed");
    emitter.instruction("shl rcx, 4");                                          // one 16-byte slot per capture
    emitter.instruction(&format!("lea r10, [r9 + rcx + {capture}]"));           // r10 = the capture's storage, past the static header
    emitter.instruction("cmp QWORD PTR [r8 + 24], 0");                          // captured by reference?
    emitter.instruction("je __rt_closure_used_variables_load");                 // a by-value capture keeps its value in the slot
    // -- a reference another variable still shares stays a reference --
    emitter.instruction("mov rax, QWORD PTR [r10]");                            // the slot holds the reference's storage
    emitter.instruction("mov QWORD PTR [rbp - 40], rax");                       // keep it across the owner lookup
    emitter.instruction("call __rt_reference_cell_shared_owner");               // rax = the managed cell, 0 for storage nobody counts
    emitter.instruction("test rax, rax");                                       // is the storage counted?
    emitter.instruction("jz __rt_closure_used_variables_cell");                 // read uncounted storage by value
    emitter.instruction("cmp DWORD PTR [rax - 12], 1");                         // does only the closure still hold it?
    emitter.instruction("jbe __rt_closure_used_variables_cell");                // php unwraps a reference nobody else shares
    emitter.instruction("mov rax, QWORD PTR [rbp - 40]");                       // the shared reference storage
    emitter.instruction("call __rt_ref_cell_incref");                           // the listed entry is one more owner
    emitter.instruction("mov rdi, rax");                                        // marker payload = the reference storage
    emitter.instruction("mov r8, QWORD PTR [rbp - 32]");                        // reload the binding row
    emitter.instruction("mov rsi, QWORD PTR [r8 + 16]");                        // the storage's payload tag
    emitter.instruction(&format!("mov r9d, {marker_scalar}"));                  // how a marker names inline nullable-integer storage
    emitter.instruction(&format!("cmp rsi, {scalar}"));                         // is it an inline scalar pair?
    emitter.instruction("cmove rsi, r9");                                       // translate the binding tag to the marker's
    emitter.instruction(&format!("mov eax, {marker}"));                         // an array element owning a share of a reference
    emitter.instruction("call __rt_mixed_from_value");                          // rax = the boxed reference marker
    emitter.instruction("jmp __rt_closure_used_variables_store");               // list it
    emitter.label("__rt_closure_used_variables_cell");
    emitter.instruction("mov r10, QWORD PTR [rbp - 40]");                       // read the value through the reference
    emitter.instruction("mov r8, QWORD PTR [rbp - 32]");                        // reload the binding row
    // -- box a copy of the value --
    emitter.label("__rt_closure_used_variables_load");
    emitter.instruction("mov rax, QWORD PTR [r8 + 16]");                        // rax = the storage's binding tag
    emitter.instruction("mov rdi, QWORD PTR [r10]");                            // rdi = its low payload word
    emitter.instruction("mov rsi, QWORD PTR [r10 + 8]");                        // rsi = its high payload word
    emitter.instruction(&format!("cmp rax, {scalar}"));                         // an inline scalar pair?
    emitter.instruction("je __rt_closure_used_variables_pair");                 // its second word is the runtime tag
    emitter.instruction("cmp rax, 7");                                          // a boxed Mixed value?
    emitter.instruction("je __rt_closure_used_variables_boxed");                // copy what the box holds
    emitter.instruction("cmp rax, 12");                                         // an erased iterable?
    emitter.instruction("je __rt_closure_used_variables_iterable");             // its heap kind tells arrays from objects
    emitter.instruction("cmp rax, 11");                                         // does the tag name a PHP value?
    emitter.instruction("jb __rt_closure_used_variables_box");                  // box it as it is
    emitter.instruction("mov eax, 8");                                          // compiler-only storage has no PHP value
    emitter.instruction("jmp __rt_closure_used_variables_box");                 // list it as null
    emitter.label("__rt_closure_used_variables_pair");
    emitter.instruction("mov rax, rsi");                                        // rax = the pair's runtime tag
    emitter.instruction("xor esi, esi");                                        // a scalar has no high word
    emitter.instruction("jmp __rt_closure_used_variables_box");                 // box it
    emitter.label("__rt_closure_used_variables_iterable");
    emitter.instruction("test rdi, rdi");                                       // is there storage?
    emitter.instruction("jz __rt_closure_used_variables_null");                 // missing storage reads as null
    emitter.instruction("movzx eax, BYTE PTR [rdi - 8]");                       // heap kind: 2 array, 3 hash, 4 object
    emitter.instruction("add rax, 2");                                          // the matching runtime tags are 4, 5 and 6
    emitter.instruction("jmp __rt_closure_used_variables_box");                 // box it
    emitter.label("__rt_closure_used_variables_null");
    emitter.instruction("mov eax, 8");                                          // runtime tag 8 = null
    emitter.instruction("jmp __rt_closure_used_variables_box");                 // box it
    emitter.label("__rt_closure_used_variables_boxed");
    emitter.instruction("mov rax, rdi");                                        // the captured box
    emitter.instruction("call __rt_mixed_unbox");                               // rax = tag, rdi and rdx = payload
    emitter.instruction("mov rsi, rdx");                                        // high payload word for the boxing helper
    emitter.label("__rt_closure_used_variables_box");
    emitter.instruction("call __rt_mixed_from_value");                          // rax = a fresh box owning a copy of the value
    emitter.label("__rt_closure_used_variables_store");
    emitter.instruction("mov rcx, rax");                                        // value = the box, whose ownership moves to the table
    emitter.instruction("xor r8d, r8d");                                        // a box has no high word
    emitter.instruction("mov r9d, 7");                                          // runtime tag 7 = boxed Mixed
    emitter.instruction("mov r10, QWORD PTR [rbp - 32]");                       // reload the binding row
    emitter.instruction("mov rsi, QWORD PTR [r10]");                            // key = the variable's name
    emitter.instruction("mov rdx, QWORD PTR [r10 + 8]");                        // and its length
    emitter.instruction("mov rdi, QWORD PTR [rbp - 16]");                       // the result table
    emitter.instruction("call __rt_hash_set");                                  // append the variable
    emitter.instruction("mov QWORD PTR [rbp - 16], rax");                       // growth may have moved the table
    emitter.label("__rt_closure_used_variables_next");
    emitter.instruction("inc QWORD PTR [rbp - 24]");                            // next capture
    emitter.instruction("jmp __rt_closure_used_variables_loop");                // keep listing
    emitter.label("__rt_closure_used_variables_done");
    emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                       // return the owned table
    emitter.instruction("leave");                                               // release the helper frame
    emitter.instruction("ret");                                                 // rax = array<string, mixed>
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::{Platform, Target};

    /// Every target keeps a shared reference as a marker, copies any other value, and appends
    /// through the ordinary hash write.
    #[test]
    fn closure_used_variables_lists_captures_on_every_architecture() {
        for target in [Target::new(Platform::MacOS, Arch::AArch64), Target::new(Platform::Linux, Arch::X86_64)] {
            let mut emitter = Emitter::new(target);
            emit_closure_used_variables(&mut emitter);
            let asm = emitter.output();
            for helper in [
                "__rt_hash_new", "__rt_reference_cell_shared_owner", "__rt_ref_cell_incref",
                "__rt_mixed_unbox", "__rt_mixed_from_value", "__rt_hash_set",
            ] {
                assert!(asm.contains(helper), "{target:?} misses {helper}");
            }
        }
    }
}
