//! Purpose:
//! Emits `__rt_array_element_ref_probe`: the read-only answer to "is this array element a PHP
//! reference that something besides the array still holds?", which backs
//! `ReflectionReference::fromArrayElement()`.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::arrays`.
//! - `crate::codegen::lower_inst::builtins::array_ref_cell::lower_array_element_ref_cell`.
//!
//! Key details:
//! - Inputs are two BORROWED boxed Mixed values: the array (indexed or hash payload) and the key
//!   (an int or a string). php looks a string key up LITERALLY, with no integer-string folding, so
//!   a string that spells an integer ("1") names no element: `__rt_hash_normalize_key` is used only
//!   to recognize that spelling, and such a key answers absent.
//! - The result is a plain integer: `-1` when the key is absent (or the value is no array), `0`
//!   when the element is not a reference, and otherwise the address of the reference cell.
//! - Two element shapes are references: a hash entry tagged 11 whose `value_lo` is the managed
//!   cell, and a boxed marker `{12|13, cell, source_tag}` found in a boxed hash entry or in a
//!   boxed indexed slot. Plain typed indexed storage cannot hold either, so it answers `0`.
//! - php's `is_ignorable_reference()` is "refcount 1": a reference only the array holds reads as a
//!   plain value. A marker is held once by its array and once per other array that shares the
//!   marker box (`__rt_ref_copy_slot` keeps a shared marker), and the cell is held once per
//!   marker and once per bound local, so the reference is live when the marker box OR the cell
//!   has more than one owner. A tagged entry has no marker box, only the cell count.
//! - The probe allocates, retains and releases nothing, and cannot throw.

use crate::codegen_support::callable_invoker_args::{
    ARRAY_GLOBAL_REF_CELL_TAG, ARRAY_LOCAL_REF_CELL_TAG,
};
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Runtime value tag of a hash entry whose `value_lo` is a managed reference cell.
const REFERENCE_CELL_VALUE_TAG: i64 = 11;

/// Emits `__rt_array_element_ref_probe` for the current target.
///
/// Input:  x0/rdi = boxed array, x1/rsi = boxed key (both borrowed)
/// Output: x0/rax = -1 absent, 0 not a (live) reference, otherwise the reference cell address
///
/// `__rt_array_element_ref_probe_raw` is the same probe for a statically typed array operand: x0/rdi
/// is the raw indexed-array or hash pointer instead of a box (the storage kind decides which).
pub fn emit_array_element_ref_probe(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_x86_64(emitter);
        return;
    }
    emit_aarch64(emitter);
}

/// Emits the ARM64 probe.
fn emit_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: array_element_ref_probe ---");
    emitter.label_global("__rt_array_element_ref_probe");
    emitter.instruction("mov x2, #0");                                          // the container is a box
    emitter.instruction("b __rt_array_element_ref_probe_core");                 // share the probe body
    emitter.label_global("__rt_array_element_ref_probe_raw");
    emitter.instruction("mov x2, #1");                                          // the container is a raw array pointer
    emitter.instruction("b __rt_array_element_ref_probe_core");                 // branch, never fall through: each global label is its own atom
    emitter.label_global("__rt_array_element_ref_probe_core");

    // Frame: [sp,#0]=container, [sp,#8]=key_lo, [sp,#16]=key_hi, [sp,#24]=key box.
    emitter.instruction("sub sp, sp, #48");                                     // reserve the probe frame
    emitter.instruction("stp x29, x30, [sp, #32]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #32");                                    // establish the probe frame pointer
    emitter.instruction("str x1, [sp, #24]");                                   // keep the borrowed key box across the array unbox
    emitter.instruction("cbnz x2, __rt_array_element_ref_probe_rawbody");       // a typed operand needs no unbox
    emitter.instruction("bl __rt_mixed_unbox");                                 // x0 = payload tag, x1 = container pointer
    emitter.instruction("cmp x0, #4");                                          // an indexed array payload?
    emitter.instruction("b.eq __rt_array_element_ref_probe_have_array");        // inspect its slots
    emitter.instruction("cmp x0, #5");                                          // a hash payload?
    emitter.instruction("b.ne __rt_array_element_ref_probe_absent");            // any other value holds no element
    emitter.instruction("b __rt_array_element_ref_probe_have_array");           // inspect its entries
    emitter.label("__rt_array_element_ref_probe_rawbody");
    emitter.instruction("cbz x0, __rt_array_element_ref_probe_absent");         // a null container holds no element
    emitter.instruction("mov x1, x0");                                          // the container pointer, as the unboxed path leaves it
    emitter.label("__rt_array_element_ref_probe_have_array");
    emitter.instruction("str x1, [sp, #0]");                                    // keep the container across the key unbox
    emitter.instruction("ldr x0, [sp, #24]");                                   // reload the borrowed key box
    emitter.instruction("bl __rt_mixed_unbox");                                 // x0 = key tag, x1/x2 = payload words
    emitter.instruction("cmp x0, #0");                                          // an integer key?
    emitter.instruction("b.eq __rt_array_element_ref_probe_int_key");           // use it as it is
    emitter.instruction("cmp x0, #1");                                          // a string key?
    emitter.instruction("b.ne __rt_array_element_ref_probe_absent");            // other key shapes were coerced before the call
    emitter.instruction("bl __rt_hash_normalize_key");                          // x1/x2 = normalized key words (integer strings become ints)
    emitter.instruction("cmn x2, #1");                                          // did the string spell an integer key (key_hi -1)?
    emitter.instruction("b.eq __rt_array_element_ref_probe_absent");            // php looks a string key up literally, and no array stores an integer spelling as a string
    emitter.instruction("b __rt_array_element_ref_probe_key_ready");            // both key shapes now sit in x1/x2
    emitter.label("__rt_array_element_ref_probe_int_key");
    emitter.instruction("mov x2, #-1");                                         // key_hi -1 marks an integer key
    emitter.label("__rt_array_element_ref_probe_key_ready");
    emitter.instruction("str x1, [sp, #8]");                                    // keep key_lo
    emitter.instruction("str x2, [sp, #16]");                                   // keep key_hi
    emitter.instruction("ldr x0, [sp, #0]");                                    // reload the container
    emitter.instruction("ldr x9, [x0, #-8]");                                   // load its packed kind word
    emitter.instruction("and x10, x9, #0xff");                                  // isolate the storage kind
    emitter.instruction("cmp x10, #3");                                         // kind 3 = hash storage
    emitter.instruction("b.eq __rt_array_element_ref_probe_hash");              // probe the bucket
    emitter.instruction("cmp x10, #2");                                         // kind 2 = indexed storage
    emitter.instruction("b.ne __rt_array_element_ref_probe_absent");            // no other storage holds elements

    // -- indexed storage: only boxed slots can hold a marker --
    emitter.instruction("cmn x2, #1");                                          // is the key an integer?
    emitter.instruction("b.ne __rt_array_element_ref_probe_absent");            // a string key never names an indexed slot
    emitter.instruction("ldr x10, [x0]");                                       // the logical length
    emitter.instruction("cmp x1, #0");                                          // a negative index is no slot
    emitter.instruction("b.lt __rt_array_element_ref_probe_absent");            // the key is absent
    emitter.instruction("cmp x1, x10");                                         // is the index past the last element?
    emitter.instruction("b.ge __rt_array_element_ref_probe_absent");            // the key is absent
    emitter.instruction("ubfx x11, x9, #8, #7");                                // the element value tag of the storage
    emitter.instruction("cmp x11, #7");                                         // are the slots boxed Mixed values?
    emitter.instruction("b.ne __rt_array_element_ref_probe_plain");             // typed slots hold no reference markers
    emitter.instruction("add x12, x0, #24");                                    // skip the indexed-array header
    emitter.instruction("ldr x0, [x12, x1, lsl #3]");                           // x0 = the slot's box
    emitter.instruction("b __rt_array_element_ref_probe_box");                  // classify the box

    // -- hash storage: a tagged cell or a boxed value that may be a marker --
    emitter.label("__rt_array_element_ref_probe_hash");
    emitter.instruction("ldr x1, [sp, #8]");                                    // x1 = key_lo
    emitter.instruction("ldr x2, [sp, #16]");                                   // x2 = key_hi
    emitter.instruction("bl __rt_hash_get");                                    // x4 = matching entry address, zero on a miss
    emitter.instruction("cbz x4, __rt_array_element_ref_probe_absent");         // the key is absent
    emitter.instruction("ldr x5, [x4, #40]");                                   // the entry's value tag
    emitter.instruction("ldr x0, [x4, #24]");                                   // the entry's value_lo
    emitter.instruction(&format!("cmp x5, #{REFERENCE_CELL_VALUE_TAG}"));       // is the entry a managed reference cell?
    emitter.instruction("b.eq __rt_array_element_ref_probe_cell");              // judge the cell's owners
    emitter.instruction("cmp x5, #7");                                          // is the entry a boxed Mixed value?
    emitter.instruction("b.ne __rt_array_element_ref_probe_plain");             // typed entries hold no reference markers

    // -- a boxed value is a reference only when it is a marker --
    emitter.label("__rt_array_element_ref_probe_box");
    emitter.instruction("cbz x0, __rt_array_element_ref_probe_plain");          // a null gap is no reference
    emitter.instruction("ldr x9, [x0]");                                        // the box's tag
    emitter.instruction(&format!("cmp x9, #{ARRAY_GLOBAL_REF_CELL_TAG}"));      // a marker over a global reference?
    emitter.instruction("b.eq __rt_array_element_ref_probe_marker");            // judge its owners
    emitter.instruction(&format!("cmp x9, #{ARRAY_LOCAL_REF_CELL_TAG}"));       // a marker over a local reference?
    emitter.instruction("b.ne __rt_array_element_ref_probe_wrapper");           // not a marker: it may still be a projected persistent reference
    emitter.label("__rt_array_element_ref_probe_marker");
    emitter.instruction("ldr x1, [x0, #8]");                                    // the marker's reference cell
    emitter.instruction("ldr w10, [x0, #-12]");                                 // how many arrays hold this marker
    emitter.instruction("cmp w10, #1");                                         // only one?
    emitter.instruction("b.hi __rt_array_element_ref_probe_live");              // a marker shared by two arrays is a live reference
    emitter.instruction("ldr w10, [x1, #-12]");                                 // how many holders the cell has
    emitter.instruction("cmp w10, #1");                                         // only this marker?
    emitter.instruction("b.hi __rt_array_element_ref_probe_live");              // a reference something else holds is live
    // -- php's one exception to the refcount-1 rule: a reference to the very array inspected --
    emitter.instruction("ldr x11, [x0, #16]");                                  // the runtime tag of the value the cell stores
    emitter.instruction("cmp x11, #7");                                         // only a boxed Mixed cell can hold the array
    emitter.instruction("b.ne __rt_array_element_ref_probe_plain");             // a typed cell holds no array
    emitter.instruction("ldr x11, [x1]");                                       // the box the reference currently holds
    emitter.instruction("cbz x11, __rt_array_element_ref_probe_plain");         // an unset cell holds nothing
    emitter.instruction("ldr x12, [x11]");                                      // that box's tag
    emitter.instruction("cmp x12, #4");                                         // an indexed array?
    emitter.instruction("b.eq __rt_array_element_ref_probe_self_check");        // compare its identity
    emitter.instruction("cmp x12, #5");                                         // a hash?
    emitter.instruction("b.ne __rt_array_element_ref_probe_plain");             // any other value is no self reference
    emitter.label("__rt_array_element_ref_probe_self_check");
    emitter.instruction("ldr x12, [x11, #8]");                                  // the array the reference holds
    emitter.instruction("ldr x13, [sp, #0]");                                   // the array being inspected
    emitter.instruction("cmp x12, x13");                                        // is the reference to the inspected array itself?
    emitter.instruction("b.ne __rt_array_element_ref_probe_plain");             // an unrelated value: the reference is ignorable
    emitter.label("__rt_array_element_ref_probe_live");
    emitter.instruction("mov x0, x1");                                          // answer with the reference cell
    emitter.instruction("b __rt_array_element_ref_probe_done");                 // return it

    // -- an `(array)` cast of a reference-bound Mixed property projects the property's persistent
    // reference wrapper itself: a nested Mixed box whose identity word is 1. It is live when
    // another holder (the property, a bound local, another array) still owns it, and the wrapper
    // is the reference's identity.
    emitter.label("__rt_array_element_ref_probe_wrapper");
    emitter.instruction("cmp x9, #7");                                          // a persistent wrapper is a nested Mixed box
    emitter.instruction("b.ne __rt_array_element_ref_probe_plain");             // an ordinary box is a plain value
    emitter.instruction("ldr x10, [x0, #16]");                                  // the reference identity word
    emitter.instruction("cmp x10, #1");                                         // only a persistent PHP reference carries identity 1
    emitter.instruction("b.ne __rt_array_element_ref_probe_plain");             // a nested value box is an ordinary copy
    emitter.instruction("ldr w10, [x0, #-12]");                                 // how many holders the wrapper has
    emitter.instruction("ldr x11, [x0, #-8]");                                  // the wrapper's kind word
    emitter.instruction("ubfx x11, x11, #18, #1");                              // the collector-only destructor pin
    emitter.instruction("sub w10, w10, w11");                                   // count only PHP-visible owners
    emitter.instruction("cmp w10, #1");                                         // only this entry?
    emitter.instruction("b.ls __rt_array_element_ref_probe_plain");             // a reference nothing else holds reads as a plain value
    emitter.instruction("b __rt_array_element_ref_probe_done");                 // answer with the wrapper, the reference's identity

    // -- a tagged hash cell: the entry owns one share --
    emitter.label("__rt_array_element_ref_probe_cell");
    emitter.instruction("ldr w10, [x0, #-12]");                                 // how many holders the cell has
    emitter.instruction("cmp w10, #1");                                         // only this entry?
    emitter.instruction("b.hi __rt_array_element_ref_probe_done");              // a shared cell is a live reference; x0 is the cell

    emitter.label("__rt_array_element_ref_probe_plain");
    emitter.instruction("mov x0, #0");                                          // not a (live) reference
    emitter.instruction("b __rt_array_element_ref_probe_done");                 // return it
    emitter.label("__rt_array_element_ref_probe_absent");
    emitter.instruction("mov x0, #-1");                                         // the key names no element
    emitter.label("__rt_array_element_ref_probe_done");
    emitter.instruction("ldp x29, x30, [sp, #32]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #48");                                     // release the probe frame
    emitter.instruction("ret");                                                 // return the answer in x0
}

/// Emits the x86_64 probe.
fn emit_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: array_element_ref_probe ---");
    emitter.label_global("__rt_array_element_ref_probe");
    emitter.instruction("xor edx, edx");                                        // the container is a box
    emitter.instruction("jmp __rt_array_element_ref_probe_core");               // share the probe body
    emitter.label_global("__rt_array_element_ref_probe_raw");
    emitter.instruction("mov edx, 1");                                          // the container is a raw array pointer
    emitter.instruction("jmp __rt_array_element_ref_probe_core");               // branch, never fall through: each global label is its own atom
    emitter.label_global("__rt_array_element_ref_probe_core");

    // Frame: [rbp-8]=container, [rbp-16]=key_lo, [rbp-24]=key_hi, [rbp-32]=key box.
    emitter.instruction("push rbp");                                            // save the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the probe frame pointer
    emitter.instruction("sub rsp, 32");                                         // reserve the probe frame, keeping calls 16-byte aligned
    emitter.instruction("mov QWORD PTR [rbp - 32], rsi");                       // keep the borrowed key box across the array unbox
    emitter.instruction("test edx, edx");                                       // a typed operand needs no unbox
    emitter.instruction("jnz __rt_array_element_ref_probe_rawbody");            // use the raw pointer
    emitter.instruction("mov rax, rdi");                                        // the unbox helper takes its box in rax
    emitter.instruction("call __rt_mixed_unbox");                               // rax = payload tag, rdi = container pointer
    emitter.instruction("cmp rax, 4");                                          // an indexed array payload?
    emitter.instruction("je __rt_array_element_ref_probe_have_array");          // inspect its slots
    emitter.instruction("cmp rax, 5");                                          // a hash payload?
    emitter.instruction("jne __rt_array_element_ref_probe_absent");             // any other value holds no element
    emitter.instruction("jmp __rt_array_element_ref_probe_have_array");         // inspect its entries
    emitter.label("__rt_array_element_ref_probe_rawbody");
    emitter.instruction("test rdi, rdi");                                       // a null container holds no element
    emitter.instruction("jz __rt_array_element_ref_probe_absent");              // the key names no element
    emitter.label("__rt_array_element_ref_probe_have_array");
    emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                        // keep the container across the key unbox
    emitter.instruction("mov rax, QWORD PTR [rbp - 32]");                       // reload the borrowed key box
    emitter.instruction("call __rt_mixed_unbox");                               // rax = key tag, rdi/rdx = payload words
    emitter.instruction("cmp rax, 0");                                          // an integer key?
    emitter.instruction("je __rt_array_element_ref_probe_int_key");             // use it as it is
    emitter.instruction("cmp rax, 1");                                          // a string key?
    emitter.instruction("jne __rt_array_element_ref_probe_absent");             // other key shapes were coerced before the call
    emitter.instruction("mov rax, rdi");                                        // the normalizer takes the string pointer in rax
    emitter.instruction("call __rt_hash_normalize_key");                        // rax/rdx = normalized key words (integer strings become ints)
    emitter.instruction("cmp rdx, -1");                                         // did the string spell an integer key?
    emitter.instruction("je __rt_array_element_ref_probe_absent");              // php looks a string key up literally, and no array stores an integer spelling as a string
    emitter.instruction("mov rsi, rax");                                        // key_lo in the hash lookup register
    emitter.instruction("jmp __rt_array_element_ref_probe_key_ready");          // both key shapes now sit in rsi/rdx
    emitter.label("__rt_array_element_ref_probe_int_key");
    emitter.instruction("mov rsi, rdi");                                        // key_lo is the integer itself
    emitter.instruction("mov rdx, -1");                                         // key_hi -1 marks an integer key
    emitter.label("__rt_array_element_ref_probe_key_ready");
    emitter.instruction("mov QWORD PTR [rbp - 16], rsi");                       // keep key_lo
    emitter.instruction("mov QWORD PTR [rbp - 24], rdx");                       // keep key_hi
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // reload the container
    emitter.instruction("mov r9, QWORD PTR [rdi - 8]");                         // load its packed kind word
    emitter.instruction("mov r10, r9");                                         // keep the full word for the element tag
    emitter.instruction("and r10, 0xff");                                       // isolate the storage kind
    emitter.instruction("cmp r10, 3");                                          // kind 3 = hash storage
    emitter.instruction("je __rt_array_element_ref_probe_hash");                // probe the bucket
    emitter.instruction("cmp r10, 2");                                          // kind 2 = indexed storage
    emitter.instruction("jne __rt_array_element_ref_probe_absent");             // no other storage holds elements

    // -- indexed storage: only boxed slots can hold a marker --
    emitter.instruction("cmp rdx, -1");                                         // is the key an integer?
    emitter.instruction("jne __rt_array_element_ref_probe_absent");             // a string key never names an indexed slot
    emitter.instruction("test rsi, rsi");                                       // a negative index is no slot
    emitter.instruction("js __rt_array_element_ref_probe_absent");              // the key is absent
    emitter.instruction("cmp rsi, QWORD PTR [rdi]");                            // is the index past the last element?
    emitter.instruction("jge __rt_array_element_ref_probe_absent");             // the key is absent
    emitter.instruction("shr r9, 8");                                           // move the element value tag down
    emitter.instruction("and r9, 0x7f");                                        // isolate the seven-bit element value tag
    emitter.instruction("cmp r9, 7");                                           // are the slots boxed Mixed values?
    emitter.instruction("jne __rt_array_element_ref_probe_plain");              // typed slots hold no reference markers
    emitter.instruction("mov rax, QWORD PTR [rdi + rsi * 8 + 24]");             // rax = the slot's box
    emitter.instruction("jmp __rt_array_element_ref_probe_box");                // classify the box

    // -- hash storage: a tagged cell or a boxed value that may be a marker --
    emitter.label("__rt_array_element_ref_probe_hash");
    emitter.instruction("call __rt_hash_get");                                  // r8 = matching entry address, zero on a miss
    emitter.instruction("test r8, r8");                                         // did the key hit?
    emitter.instruction("jz __rt_array_element_ref_probe_absent");              // the key is absent
    emitter.instruction("mov r9, QWORD PTR [r8 + 40]");                         // the entry's value tag
    emitter.instruction("mov rax, QWORD PTR [r8 + 24]");                        // the entry's value_lo
    emitter.instruction(&format!("cmp r9, {REFERENCE_CELL_VALUE_TAG}"));        // is the entry a managed reference cell?
    emitter.instruction("je __rt_array_element_ref_probe_cell");                // judge the cell's owners
    emitter.instruction("cmp r9, 7");                                           // is the entry a boxed Mixed value?
    emitter.instruction("jne __rt_array_element_ref_probe_plain");              // typed entries hold no reference markers

    // -- a boxed value is a reference only when it is a marker --
    emitter.label("__rt_array_element_ref_probe_box");
    emitter.instruction("test rax, rax");                                       // a null gap is no reference
    emitter.instruction("jz __rt_array_element_ref_probe_plain");               // plain value
    emitter.instruction("mov r9, QWORD PTR [rax]");                             // the box's tag
    emitter.instruction(&format!("cmp r9, {ARRAY_GLOBAL_REF_CELL_TAG}"));       // a marker over a global reference?
    emitter.instruction("je __rt_array_element_ref_probe_marker");              // judge its owners
    emitter.instruction(&format!("cmp r9, {ARRAY_LOCAL_REF_CELL_TAG}"));        // a marker over a local reference?
    emitter.instruction("jne __rt_array_element_ref_probe_wrapper");            // not a marker: it may still be a projected persistent reference
    emitter.label("__rt_array_element_ref_probe_marker");
    emitter.instruction("mov rcx, QWORD PTR [rax + 8]");                        // the marker's reference cell
    emitter.instruction("cmp DWORD PTR [rax - 12], 1");                         // how many arrays hold this marker?
    emitter.instruction("ja __rt_array_element_ref_probe_live");                // a marker shared by two arrays is a live reference
    emitter.instruction("cmp DWORD PTR [rcx - 12], 1");                         // how many holders the cell has
    emitter.instruction("ja __rt_array_element_ref_probe_live");                // a reference something else holds is live
    // -- php's one exception to the refcount-1 rule: a reference to the very array inspected --
    emitter.instruction("cmp QWORD PTR [rax + 16], 7");                         // only a boxed Mixed cell can hold the array
    emitter.instruction("jne __rt_array_element_ref_probe_plain");              // a typed cell holds no array
    emitter.instruction("mov r11, QWORD PTR [rcx]");                            // the box the reference currently holds
    emitter.instruction("test r11, r11");                                       // an unset cell holds nothing
    emitter.instruction("jz __rt_array_element_ref_probe_plain");               // plain value
    emitter.instruction("mov r10, QWORD PTR [r11]");                            // that box's tag
    emitter.instruction("cmp r10, 4");                                          // an indexed array?
    emitter.instruction("je __rt_array_element_ref_probe_self_check");          // compare its identity
    emitter.instruction("cmp r10, 5");                                          // a hash?
    emitter.instruction("jne __rt_array_element_ref_probe_plain");              // any other value is no self reference
    emitter.label("__rt_array_element_ref_probe_self_check");
    emitter.instruction("mov r10, QWORD PTR [r11 + 8]");                        // the array the reference holds
    emitter.instruction("cmp r10, QWORD PTR [rbp - 8]");                        // is the reference to the inspected array itself?
    emitter.instruction("jne __rt_array_element_ref_probe_plain");              // an unrelated value: the reference is ignorable
    emitter.label("__rt_array_element_ref_probe_live");
    emitter.instruction("mov rax, rcx");                                        // answer with the reference cell
    emitter.instruction("jmp __rt_array_element_ref_probe_done");               // return it

    // -- a projected persistent reference wrapper (see the AArch64 probe) --
    emitter.label("__rt_array_element_ref_probe_wrapper");
    emitter.instruction("cmp r9, 7");                                           // a persistent wrapper is a nested Mixed box
    emitter.instruction("jne __rt_array_element_ref_probe_plain");              // an ordinary box is a plain value
    emitter.instruction("cmp QWORD PTR [rax + 16], 1");                         // only a persistent PHP reference carries identity 1
    emitter.instruction("jne __rt_array_element_ref_probe_plain");              // a nested value box is an ordinary copy
    emitter.instruction("mov r10d, DWORD PTR [rax - 12]");                      // how many holders the wrapper has
    emitter.instruction("mov r11, QWORD PTR [rax - 8]");                        // the wrapper's kind word
    emitter.instruction("shr r11, 18");                                         // move the collector-only destructor pin down
    emitter.instruction("and r11d, 1");                                         // isolate it
    emitter.instruction("sub r10d, r11d");                                      // count only PHP-visible owners
    emitter.instruction("cmp r10d, 1");                                         // only this entry?
    emitter.instruction("jbe __rt_array_element_ref_probe_plain");              // a reference nothing else holds reads as a plain value
    emitter.instruction("jmp __rt_array_element_ref_probe_done");               // answer with the wrapper, the reference's identity

    // -- a tagged hash cell: the entry owns one share --
    emitter.label("__rt_array_element_ref_probe_cell");
    emitter.instruction("cmp DWORD PTR [rax - 12], 1");                         // how many holders the cell has
    emitter.instruction("ja __rt_array_element_ref_probe_done");                // a shared cell is a live reference; rax is the cell

    emitter.label("__rt_array_element_ref_probe_plain");
    emitter.instruction("xor eax, eax");                                        // not a (live) reference
    emitter.instruction("jmp __rt_array_element_ref_probe_done");               // return it
    emitter.label("__rt_array_element_ref_probe_absent");
    emitter.instruction("mov rax, -1");                                         // the key names no element
    emitter.label("__rt_array_element_ref_probe_done");
    emitter.instruction("leave");                                               // release the probe frame
    emitter.instruction("ret");                                                 // return the answer in rax
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both architectures define the probe once, read the marker tags and both owner counts, and
    /// never allocate, retain, release or throw.
    #[test]
    fn element_ref_probe_is_symmetric_and_read_only() {
        for name in ["macos-aarch64", "linux-aarch64", "linux-x86_64"] {
            let target = crate::codegen_support::platform::Target::parse(name).unwrap();
            let mut emitter = Emitter::new(target);
            emit_array_element_ref_probe(&mut emitter);
            let output = emitter.output();
            assert_eq!(output.matches("__rt_array_element_ref_probe:").count(), 1, "{name}");
            assert_eq!(output.matches("__rt_array_element_ref_probe_raw:").count(), 1, "{name}");
            for needed in ["__rt_mixed_unbox", "__rt_hash_normalize_key", "__rt_hash_get"] {
                assert!(output.contains(needed), "{name}: {needed}");
            }
            for forbidden in ["__rt_heap_alloc", "__rt_incref", "__rt_decref", "__rt_throw_current"] {
                assert!(!output.contains(forbidden), "{name}: {forbidden}");
            }
        }
    }
}
