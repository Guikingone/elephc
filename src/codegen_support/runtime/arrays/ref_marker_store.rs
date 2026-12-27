//! Purpose:
//! Emits the `__rt_ref_marker_store` runtime helper: a plain assignment to an array element that
//! is a PHP reference writes THROUGH the reference instead of replacing it.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::arrays`.
//! - `__rt_hash_set` and `__rt_array_set_mixed`, when the slot being overwritten holds a marker.
//!
//! Key details:
//! - A marker box is `{tag 12|13, cell, source_tag}`. The helper handles the one cell shape an
//!   element reference creates, a cell holding a boxed Mixed handle (`source_tag` 7): the
//!   incoming value becomes a Mixed box, is installed in the cell, and the box it replaces is
//!   released. Every alias of the cell -- the bound local, other arrays sharing the marker --
//!   then reads the new value.
//! - The incoming value is CONSUMED, as it would have been by the slot write. A non-Mixed value
//!   is boxed with `__rt_mixed_from_value`, which retains its payload, so the caller's own
//!   reference to that payload is dropped afterwards.
//! - The cell of a declared typed property judges the value first (`__rt_reference_store_admit`),
//!   which may throw. A copy-on-write split publishes its new container only when the writer
//!   returns, so a SHARED container's marker is written before the split: `__rt_hash_set` selects
//!   it in `hash_set_reference_layout`, `__rt_array_set_mixed` in `emit_shared_marker_store`.
//! - A cell with unboxed storage is left alone and reported as unhandled (`0`), so the caller keeps its own
//!   replacement path; nothing is consumed in that case.

use crate::codegen_support::callable_invoker_args::{
    ARRAY_GLOBAL_REF_CELL_TAG, ARRAY_LOCAL_REF_CELL_TAG, INVOKER_ARG_REF_CELL_TAG,
};
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Emits `__rt_ref_marker_store` for the current target.
///
/// Input:  x0/rdi = marker box, x1/rsi = value_lo, x2/rdx = value_hi, x3/rcx = value tag
/// Output: x0/rax = 1 when the value was written through the reference, 0 when the cell is typed
pub fn emit_ref_marker_store(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_ref_marker_store_x86_64(emitter);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: ref_marker_store ---");
    emitter.label_global("__rt_ref_marker_store");

    emitter.instruction("ldr x9, [x0, #16]");                                   // load the runtime tag of the value the cell stores
    emitter.instruction("cmp x9, #7");                                          // only cells holding a boxed Mixed handle are written here
    emitter.instruction("b.ne __rt_ref_marker_store_typed");                    // a typed cell stays with the caller's replacement path

    // Frame: [sp,#0]=cell, [sp,#8]=value_lo, [sp,#16]=value tag, [sp,#24]=box to install.
    emitter.instruction("sub sp, sp, #48");                                     // reserve the helper frame
    emitter.instruction("stp x29, x30, [sp, #32]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #32");                                    // establish the helper frame pointer
    emitter.instruction("ldr x9, [x0, #8]");                                    // load the shared reference cell from the marker
    emitter.instruction("str x9, [sp, #0]");                                    // keep the cell across the boxing and release calls
    emitter.instruction("cmp x3, #7");                                          // is the incoming value already a boxed Mixed handle?
    emitter.instruction("b.eq __rt_ref_marker_store_have_box");                 // an owned box is installed as it stands
    emitter.instruction("str x1, [sp, #8]");                                    // keep the consumed payload to drop the caller's reference
    emitter.instruction("str x3, [sp, #16]");                                   // keep the consumed payload's tag
    emitter.instruction("mov x0, x3");                                          // box the incoming value under its own tag
    emitter.instruction("bl __rt_mixed_from_value");                            // x0 = a new box that retains the payload
    emitter.instruction("str x0, [sp, #24]");                                   // keep the new box across the payload release
    emitter.instruction("ldr x9, [sp, #16]");                                   // reload the consumed payload's tag
    emitter.instruction("cmp x9, #1");                                          // strings are refcounted heap payloads
    emitter.instruction("b.eq __rt_ref_marker_store_drop");                     // drop the caller's string reference
    emitter.instruction("cmp x9, #4");                                          // arrays, hashes and objects occupy tags 4 through 6
    emitter.instruction("b.lo __rt_ref_marker_store_boxed");                    // scalars own nothing
    emitter.instruction("cmp x9, #6");                                          // is the payload a heap container or object?
    emitter.instruction("b.hi __rt_ref_marker_store_other");                    // tags above 6 are checked for a callable descriptor
    emitter.label("__rt_ref_marker_store_drop");
    emitter.instruction("ldr x0, [sp, #8]");                                    // the consumed payload the box now retains
    emitter.instruction("bl __rt_decref_any");                                  // drop the reference the caller handed over
    emitter.instruction("b __rt_ref_marker_store_boxed");                       // the payload reference is dropped
    emitter.label("__rt_ref_marker_store_other");
    emitter.instruction("cmp x9, #10");                                         // a callable descriptor is retained by the box like a container
    emitter.instruction("b.ne __rt_ref_marker_store_boxed");                    // other tags keep their payload with the box
    emitter.instruction("ldr x0, [sp, #8]");                                    // the consumed descriptor the box now retains
    emitter.instruction("bl __rt_callable_descriptor_release");                 // drop the share the caller handed over
    emitter.label("__rt_ref_marker_store_boxed");
    emitter.instruction("ldr x1, [sp, #24]");                                   // the box to install
    emitter.label("__rt_ref_marker_store_have_box");
    // -- a typed property's cell converts the value or throws php's `TypeError` before the store --
    emitter.instruction("ldr x0, [sp, #0]");                                    // the shared reference cell judges the owned box in x1
    emitter.instruction("bl __rt_reference_store_admit");                       // x0 = the owned box to install
    emitter.instruction("mov x1, x0");                                          // the accepted or converted box
    emitter.instruction("ldr x9, [sp, #0]");                                    // reload the shared reference cell
    emitter.instruction("ldr x0, [x9]");                                        // the box the reference held until now
    emitter.instruction("str x1, [x9]");                                        // every alias of the cell now reads the new value
    emitter.instruction("bl __rt_decref_mixed");                                // release the replaced box (null-safe)
    emitter.instruction("mov x0, #1");                                          // report the write as handled
    emitter.instruction("ldp x29, x30, [sp, #32]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #48");                                     // release the helper frame
    emitter.instruction("ret");                                                 // return to the slot writer

    emitter.label("__rt_ref_marker_store_typed");
    emitter.instruction("mov x0, #0");                                          // report a typed cell: nothing was consumed
    emitter.instruction("ret");                                                 // return to the slot writer
}

/// x86_64 variant of `__rt_ref_marker_store`.
fn emit_ref_marker_store_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: ref_marker_store ---");
    emitter.label_global("__rt_ref_marker_store");

    emitter.instruction("mov r10, QWORD PTR [rdi + 16]");                       // load the runtime tag of the value the cell stores
    emitter.instruction("cmp r10, 7");                                          // only cells holding a boxed Mixed handle are written here
    emitter.instruction("jne __rt_ref_marker_store_typed");                     // a typed cell stays with the caller's replacement path

    // Frame: [rbp-8]=cell, [rbp-16]=value_lo, [rbp-24]=value tag, [rbp-32]=box to install.
    emitter.instruction("push rbp");                                            // save the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame pointer
    emitter.instruction("sub rsp, 32");                                         // reserve the helper frame, keeping calls 16-byte aligned
    emitter.instruction("mov r10, QWORD PTR [rdi + 8]");                        // load the shared reference cell from the marker
    emitter.instruction("mov QWORD PTR [rbp - 8], r10");                        // keep the cell across the boxing and release calls
    emitter.instruction("mov r11, rsi");                                        // the incoming box, when the value is already Mixed
    emitter.instruction("cmp rcx, 7");                                          // is the incoming value already a boxed Mixed handle?
    emitter.instruction("je __rt_ref_marker_store_have_box");                   // an owned box is installed as it stands
    emitter.instruction("mov QWORD PTR [rbp - 16], rsi");                       // keep the consumed payload to drop the caller's reference
    emitter.instruction("mov QWORD PTR [rbp - 24], rcx");                       // keep the consumed payload's tag
    emitter.instruction("mov rax, rcx");                                        // box the incoming value under its own tag
    emitter.instruction("mov rdi, rsi");                                        // the payload low word
    emitter.instruction("mov rsi, rdx");                                        // the payload high word
    emitter.instruction("call __rt_mixed_from_value");                          // rax = a new box that retains the payload
    emitter.instruction("mov QWORD PTR [rbp - 32], rax");                       // keep the new box across the payload release
    emitter.instruction("mov r10, QWORD PTR [rbp - 24]");                       // reload the consumed payload's tag
    emitter.instruction("cmp r10, 1");                                          // strings are refcounted heap payloads
    emitter.instruction("je __rt_ref_marker_store_drop");                       // drop the caller's string reference
    emitter.instruction("cmp r10, 4");                                          // arrays, hashes and objects occupy tags 4 through 6
    emitter.instruction("jb __rt_ref_marker_store_boxed");                      // scalars own nothing
    emitter.instruction("cmp r10, 6");                                          // is the payload a heap container or object?
    emitter.instruction("ja __rt_ref_marker_store_other");                      // tags above 6 are checked for a callable descriptor
    emitter.label("__rt_ref_marker_store_drop");
    emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                       // the consumed payload the box now retains
    emitter.instruction("call __rt_decref_any");                                // drop the reference the caller handed over
    emitter.instruction("jmp __rt_ref_marker_store_boxed");                     // the payload reference is dropped
    emitter.label("__rt_ref_marker_store_other");
    emitter.instruction("cmp r10, 10");                                         // a callable descriptor is retained by the box like a container
    emitter.instruction("jne __rt_ref_marker_store_boxed");                     // other tags keep their payload with the box
    emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                       // the consumed descriptor the box now retains
    emitter.instruction("call __rt_callable_descriptor_release");               // drop the share the caller handed over
    emitter.label("__rt_ref_marker_store_boxed");
    emitter.instruction("mov r11, QWORD PTR [rbp - 32]");                       // the box to install
    emitter.label("__rt_ref_marker_store_have_box");
    // -- a typed property's cell converts the value or throws php's `TypeError` before the store --
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // the shared reference cell judges the owned box
    emitter.instruction("mov rsi, r11");                                        // the owned box to judge
    emitter.instruction("call __rt_reference_store_admit");                     // rax = the owned box to install
    emitter.instruction("mov r11, rax");                                        // the accepted or converted box
    emitter.instruction("mov r10, QWORD PTR [rbp - 8]");                        // reload the shared reference cell
    emitter.instruction("mov rax, QWORD PTR [r10]");                            // the box the reference held until now
    emitter.instruction("mov QWORD PTR [r10], r11");                            // every alias of the cell now reads the new value
    emitter.instruction("call __rt_decref_mixed");                              // release the replaced box (null-safe)
    emitter.instruction("mov rax, 1");                                          // report the write as handled
    emitter.instruction("leave");                                               // release the helper frame
    emitter.instruction("ret");                                                 // return to the slot writer

    emitter.label("__rt_ref_marker_store_typed");
    emitter.instruction("xor eax, eax");                                        // report a typed cell: nothing was consumed
    emitter.instruction("ret");                                                 // return to the slot writer
}

/// Writes through the marker a SHARED indexed array holds at the target index, before the split.
///
/// Emitted in the frame of `__rt_array_set_mixed`, which jumps to `handled` with the array it
/// received unchanged. Every copy shares the marker's cell, so no copy has to be separated, and a
/// refused value leaves the caller's array owned as it was.
pub(super) fn emit_shared_marker_store(emitter: &mut Emitter, handled: &str) {
    let split = "__rt_array_set_mixed_split";
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("ldr w9, [x0, #-12]");                          // count the owners of the destination array
            emitter.instruction("cmp w9, #1");                                  // a unique array is written in place
            emitter.instruction(&format!("b.ls {split}"));                      // its marker is found by the ordinary path
            emitter.instruction("ldr x9, [x0, #-8]");                           // load the packed heap-kind/value_type word
            emitter.instruction("ubfx x9, x9, #8, #7");                         // isolate the slot value_type
            emitter.instruction("cmp x9, #7");                                  // only boxed Mixed slots can hold a marker
            emitter.instruction(&format!("b.ne {split}"));                      // concrete slots take the ordinary path
            emitter.instruction("ldr x9, [x0]");                                // load the logical length
            emitter.instruction("cmp x1, x9");                                  // does the index name an existing slot?
            emitter.instruction(&format!("b.hs {split}"));                      // negative and new indexes take the ordinary path
            emitter.instruction("add x9, x0, #24");                             // compute the indexed-array data base
            emitter.instruction("ldr x9, [x9, x1, lsl #3]");                    // load the box the slot holds
            emitter.instruction(&format!("cbz x9, {split}"));                   // a null gap holds no marker
            emitter.instruction("ldr x10, [x9]");                               // inspect the box's tag
            emitter.instruction(&format!("sub x10, x10, #{ARRAY_GLOBAL_REF_CELL_TAG}")); // the owning marker tags are consecutive
            emitter.instruction("cmp x10, #1");                                 // is it a global or local reference marker?
            emitter.instruction(&format!("b.hi {split}"));                      // ordinary boxes are replaced after the split
            emitter.instruction("ldr x10, [x9, #16]");                          // load the storage tag of the referenced cell
            emitter.instruction("cmp x10, #7");                                 // only a boxed cell is written through
            emitter.instruction(&format!("b.ne {split}"));                      // an unboxed cell keeps the ordinary path
            emitter.instruction(&format!("cbz x2, {split}_through"));           // a null box is a plain value
            emitter.instruction("ldr x10, [x2]");                               // inspect the incoming box's tag
            emitter.instruction(&format!("sub x10, x10, #{INVOKER_ARG_REF_CELL_TAG}")); // the three reference markers have consecutive tags
            emitter.instruction("cmp x10, #2");                                 // is the incoming value a reference itself?
            emitter.instruction(&format!("b.ls {split}"));                      // `=&` rebinds the slot of the separated copy
            emitter.label(&format!("{split}_through"));
            emitter.instruction("str x0, [sp, #24]");                           // the array the caller passed is the one it keeps
            emitter.instruction("mov x0, x9");                                  // the slot's marker box
            emitter.instruction("mov x1, x2");                                  // the incoming box is the value to write through
            emitter.instruction("mov x2, #0");                                  // a box has no high payload word
            emitter.instruction("mov x3, #7");                                  // runtime value tag 7 = boxed Mixed
            emitter.instruction("bl __rt_ref_marker_store");                    // write the value into the shared reference cell
            emitter.instruction(&format!("b {handled}"));                       // return the unchanged array
        }
        Arch::X86_64 => {
            emitter.instruction("cmp DWORD PTR [rdi - 12], 1");                 // a unique array is written in place
            emitter.instruction(&format!("jbe {split}"));                       // its marker is found by the ordinary path
            emitter.instruction("mov r10, QWORD PTR [rdi - 8]");                // load the packed heap-kind/value_type word
            emitter.instruction("and r10d, 0x7f00");                            // isolate the slot value_type
            emitter.instruction("cmp r10d, 0x700");                             // only boxed Mixed slots can hold a marker
            emitter.instruction(&format!("jne {split}"));                       // concrete slots take the ordinary path
            emitter.instruction("cmp rsi, QWORD PTR [rdi]");                    // does the index name an existing slot?
            emitter.instruction(&format!("jae {split}"));                       // negative and new indexes take the ordinary path
            emitter.instruction("mov r10, QWORD PTR [rdi + 24 + rsi * 8]");     // load the box the slot holds
            emitter.instruction("test r10, r10");                               // a null gap holds no marker
            emitter.instruction(&format!("jz {split}"));                        // it is replaced after the split
            emitter.instruction("mov r11, QWORD PTR [r10]");                    // inspect the box's tag
            emitter.instruction(&format!("sub r11, {ARRAY_GLOBAL_REF_CELL_TAG}")); // the owning marker tags are consecutive
            emitter.instruction("cmp r11, 1");                                  // is it a global or local reference marker?
            emitter.instruction(&format!("ja {split}"));                        // ordinary boxes are replaced after the split
            emitter.instruction("cmp QWORD PTR [r10 + 16], 7");                 // only a boxed cell is written through
            emitter.instruction(&format!("jne {split}"));                       // an unboxed cell keeps the ordinary path
            emitter.instruction("test rdx, rdx");                               // a null box is a plain value
            emitter.instruction(&format!("jz {split}_through"));                // write it through the reference
            emitter.instruction("mov r11, QWORD PTR [rdx]");                    // inspect the incoming box's tag
            emitter.instruction(&format!("sub r11, {INVOKER_ARG_REF_CELL_TAG}")); // the three reference markers have consecutive tags
            emitter.instruction("cmp r11, 2");                                  // is the incoming value a reference itself?
            emitter.instruction(&format!("jbe {split}"));                       // `=&` rebinds the slot of the separated copy
            emitter.label(&format!("{split}_through"));
            emitter.instruction("mov QWORD PTR [rbp - 32], rdi");               // the array the caller passed is the one it keeps
            emitter.instruction("mov rdi, r10");                                // the slot's marker box
            emitter.instruction("mov rsi, rdx");                                // the incoming box is the value to write through
            emitter.instruction("xor edx, edx");                                // a box has no high payload word
            emitter.instruction("mov ecx, 7");                                  // runtime value tag 7 = boxed Mixed
            emitter.instruction("call __rt_ref_marker_store");                  // write the value into the shared reference cell
            emitter.instruction(&format!("jmp {handled}"));                     // return the unchanged array
        }
    }
    const _: () = assert!(ARRAY_LOCAL_REF_CELL_TAG == ARRAY_GLOBAL_REF_CELL_TAG + 1
        && ARRAY_GLOBAL_REF_CELL_TAG == INVOKER_ARG_REF_CELL_TAG + 1);
    emitter.label(split);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::{Platform, Target};

    /// The declared type judges the value before the cell changes, and before a shared array splits.
    #[test]
    fn marker_store_judges_before_installing_and_before_splitting() {
        for target in [
            Target::new(Platform::MacOS, Arch::AArch64),
            Target::new(Platform::Linux, Arch::AArch64),
            Target::new(Platform::Linux, Arch::X86_64),
        ] {
            let mut emitter = Emitter::new(target);
            emit_ref_marker_store(&mut emitter);
            let asm = emitter.output();
            let judge = asm.find("__rt_reference_store_admit").expect("typed cells are judged");
            assert!(judge < asm.find("__rt_decref_mixed").expect("the old box is released"), "{target}");

            let mut emitter = Emitter::new(target);
            super::super::array_set_mixed::emit_array_set_mixed(&mut emitter);
            let asm = emitter.output();
            let through = asm.find("__rt_ref_marker_store").expect("shared marker write");
            assert!(through < asm.find("__rt_array_ensure_unique").expect("the split"), "{target}");
        }
    }
}
