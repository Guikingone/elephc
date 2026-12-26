//! Purpose:
//! Emits the serializer of PHP references: an array entry or a property bound by reference
//! writes its value the first time the reference is met and `R:<n>;` every later time.
//!
//! Called from:
//! - `super::emit_serialize()`, for the hash loop, the property walks and boxed reference markers.
//!
//! Key details:
//! - A reference is identified by its canonical wrapper when it has one, by its managed cell
//!   otherwise. Both live in the seen-objects registry `__rt_serialize_obj_ref` keeps.
//! - As in php, a reference to an object is registered as the OBJECT, so that a later plain use of
//!   the object writes `r:<n>;`, and `R:<n>;` takes no value number of its own.
//! - A property slot whose storage is a reference cell is a PHP reference only while another
//!   owner shares the cell; a cell nobody else holds serializes as an ordinary value.

use crate::codegen_support::platform::Arch;
use crate::codegen_support::sentinels::{emit_branch_if_null_container, SERPROP_REFERENCE_PROPERTY_FLAG};
use crate::codegen_support::{abi, emit::Emitter};

/// Frame slot of the reference cell.
const CELL: usize = 8;
/// Frame slot of the referenced value's runtime tag.
const TAG: usize = 16;
/// Frame slot of the referenced value's low payload word.
const LOW: usize = 24;
/// Frame slot of the referenced value's high payload word.
const HIGH: usize = 32;
/// Frame slot of the pointer the registry identifies the reference by.
const IDENTITY: usize = 40;
/// Frame slot of the recorded value number of a reference already written.
const INDEX: usize = 48;
/// Frame size of both helpers.
const FRAME: usize = 80;

/// Emits `__rt_serialize_reference` and `__rt_serialize_property_reference`.
///
/// Both take (cell, value tag, value low word, value high word) in the integer argument registers
/// and append the wire bytes to the active stream.
pub(super) fn emit(emitter: &mut Emitter) {
    emit_reference(emitter);
    emit_property_reference(emitter);
}

/// Emits the shared entry: store the arguments, then resolve the reference's identity.
fn emit_entry(emitter: &mut Emitter, symbol: &str) {
    emitter.blank();
    emitter.comment(&format!("--- runtime: {} ---", symbol.trim_start_matches("__rt_")));
    emitter.label_global(symbol);
    abi::emit_frame_prologue(emitter, FRAME);
    for (index, slot) in [CELL, TAG, LOW, HIGH].into_iter().enumerate() {
        let register = abi::int_arg_reg_name(emitter.target, index);
        abi::store_at_offset(emitter, register, slot);
    }
    let result = abi::int_result_reg(emitter);
    let ready = format!("{symbol}_identity");
    abi::load_at_offset(emitter, result, CELL);
    abi::emit_call_label(emitter, "__rt_reference_cell_canonical");
    abi::emit_branch_if_int_result_nonzero(emitter, &ready);
    abi::load_at_offset(emitter, result, CELL);
    abi::emit_call_label(emitter, "__rt_reference_cell_owner");
    emitter.label(&ready);
    abi::store_at_offset(emitter, result, IDENTITY);
}

/// Loads the four stored arguments back into the integer argument registers, starting at `first`.
fn emit_reload_arguments(emitter: &mut Emitter, slots: &[usize]) {
    for (index, slot) in slots.iter().enumerate() {
        let register = abi::int_arg_reg_name(emitter.target, index);
        abi::load_at_offset(emitter, register, *slot);
    }
}

/// Emits `__rt_serialize_property_reference`: a slot that shares its cell is a reference, any other
/// is an ordinary value.
fn emit_property_reference(emitter: &mut Emitter) {
    let symbol = "__rt_serialize_property_reference";
    let plain = "__rt_serialize_property_reference_plain";
    let done = "__rt_serialize_property_reference_done";
    emit_entry(emitter, symbol);
    abi::emit_branch_if_int_result_zero(emitter, plain);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("ldur w9, [x0, #-12]");                         // owners of the wrapper or cell that identifies the reference
            emitter.instruction("cmp w9, #1");                                  // does anything but this property hold it?
            emitter.instruction(&format!("b.ls {plain}"));                      // an unshared cell is only how the property is stored
        }
        Arch::X86_64 => {
            emitter.instruction("cmp DWORD PTR [rax - 12], 1");                 // does anything but this property hold the wrapper or cell?
            emitter.instruction(&format!("jbe {plain}"));                       // an unshared cell is only how the property is stored
        }
    }
    emit_reload_arguments(emitter, &[CELL, TAG, LOW, HIGH]);
    abi::emit_call_label(emitter, "__rt_serialize_reference");
    abi::emit_jump(emitter, done);
    emitter.label(plain);
    emit_reload_arguments(emitter, &[TAG, LOW, HIGH]);
    abi::emit_call_label(emitter, "__rt_serialize_value");
    emitter.label(done);
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
}

/// Emits `__rt_serialize_reference`: `R:<n>;` for a reference already written, else its value.
fn emit_reference(emitter: &mut Emitter) {
    let symbol = "__rt_serialize_reference";
    let known = "__rt_serialize_reference_known";
    let boxed = "__rt_serialize_reference_boxed";
    let null = "__rt_serialize_reference_null";
    let unboxed = "__rt_serialize_reference_unboxed";
    let scan = "__rt_serialize_reference_scan";
    let fresh = "__rt_serialize_reference_fresh";
    let value = "__rt_serialize_reference_value";
    let done = "__rt_serialize_reference_done";
    let result = abi::int_result_reg(emitter);
    emit_entry(emitter, symbol);
    abi::emit_branch_if_int_result_nonzero(emitter, known);
    abi::load_at_offset(emitter, result, CELL);
    abi::store_at_offset(emitter, result, IDENTITY);
    emitter.label(known);

    // -- the value behind the reference decides how it is identified --
    match emitter.target.arch {
        Arch::AArch64 => {
            abi::load_at_offset(emitter, "x9", TAG);
            emitter.instruction("cmp x9, #7");                                  // does the cell hold a boxed value?
            emitter.instruction(&format!("b.eq {boxed}"));                      // read the concrete value out of the box
        }
        Arch::X86_64 => {
            abi::load_at_offset(emitter, "r10", TAG);
            emitter.instruction("cmp r10, 7");                                  // does the cell hold a boxed value?
            emitter.instruction(&format!("je {boxed}"));                        // read the concrete value out of the box
        }
    }
    abi::emit_jump(emitter, unboxed);
    emitter.label(boxed);
    abi::load_at_offset(emitter, result, LOW);
    let scratch = abi::secondary_scratch_reg(emitter);
    emit_branch_if_null_container(emitter, result, scratch, null);
    abi::emit_call_label(emitter, "__rt_mixed_unbox");
    let (tag, low, high) = match emitter.target.arch {
        Arch::AArch64 => ("x0", "x1", "x2"),
        Arch::X86_64 => ("rax", "rdi", "rdx"),
    };
    abi::store_at_offset(emitter, tag, TAG);
    abi::store_at_offset(emitter, low, LOW);
    abi::store_at_offset(emitter, high, HIGH);
    abi::emit_jump(emitter, unboxed);
    emitter.label(null);
    abi::emit_load_int_immediate(emitter, result, 8);
    abi::store_at_offset(emitter, result, TAG);
    emitter.label(unboxed);

    // -- has this reference, or the object it holds, been written already? --
    match emitter.target.arch {
        Arch::AArch64 => {
            abi::load_at_offset(emitter, "x9", TAG);
            abi::load_at_offset(emitter, "x10", LOW);
            abi::load_at_offset(emitter, "x11", IDENTITY);
            emitter.instruction("cmp x9, #6");                                  // does the reference hold an object?
            emitter.instruction("csel x11, x10, x11, eq");                      // php identifies such a reference by the object
            abi::store_at_offset(emitter, "x11", IDENTITY);
            abi::emit_load_symbol_to_reg(emitter, "x9", "_ser_obj_count", 0);
            abi::emit_symbol_address(emitter, "x10", "_ser_obj_ptrs");
            emitter.instruction("mov x12, #0");                                 // start at the first registered identity
            emitter.label(scan);
            emitter.instruction("cmp x12, x9");                                 // every registered identity compared?
            emitter.instruction(&format!("b.hs {fresh}"));                      // first use of this reference
            emitter.instruction("ldr x13, [x10, x12, lsl #3]");                 // registered identity
            emitter.instruction("add x12, x12, #1");                            // step to the next entry
            emitter.instruction("cmp x13, x11");                                // the same reference?
            emitter.instruction(&format!("b.ne {scan}"));                       // keep looking
            abi::emit_symbol_address(emitter, "x10", "_ser_obj_idxs");
            emitter.instruction("sub x12, x12, #1");                            // step back to the matching entry
            emitter.instruction("ldr x0, [x10, x12, lsl #3]");                  // the number its value took
        }
        Arch::X86_64 => {
            abi::load_at_offset(emitter, "r11", IDENTITY);
            emitter.instruction(&format!("cmp QWORD PTR [rbp - {TAG}], 6"));    // does the reference hold an object?
            emitter.instruction(&format!("cmove r11, QWORD PTR [rbp - {LOW}]")); // php identifies such a reference by the object
            abi::store_at_offset(emitter, "r11", IDENTITY);
            abi::emit_load_symbol_to_reg(emitter, "r9", "_ser_obj_count", 0);
            abi::emit_symbol_address(emitter, "r10", "_ser_obj_ptrs");
            emitter.instruction("xor ecx, ecx");                                // start at the first registered identity
            emitter.label(scan);
            emitter.instruction("cmp rcx, r9");                                 // every registered identity compared?
            emitter.instruction(&format!("jae {fresh}"));                       // first use of this reference
            emitter.instruction("add rcx, 1");                                  // step to the next entry
            emitter.instruction("cmp QWORD PTR [r10 + rcx * 8 - 8], r11");      // the same reference?
            emitter.instruction(&format!("jne {scan}"));                        // keep looking
            abi::emit_symbol_address(emitter, "r10", "_ser_obj_idxs");
            emitter.instruction("mov rax, QWORD PTR [r10 + rcx * 8 - 8]");      // the number its value took
        }
    }
    abi::store_at_offset(emitter, result, INDEX);
    super::emit_append_literal(emitter, b"R:", "the reference prefix");
    abi::load_at_offset(emitter, result, INDEX);
    abi::emit_call_label(emitter, "__rt_serialize_uint");
    super::emit_append_literal(emitter, b";", "the reference terminator");
    abi::emit_jump(emitter, done);

    // -- first use: an object registers itself, any other value registers its reference --
    emitter.label(fresh);
    match emitter.target.arch {
        Arch::AArch64 => {
            abi::load_at_offset(emitter, "x9", TAG);
            emitter.instruction("cmp x9, #6");                                  // does the reference hold an object?
            emitter.instruction(&format!("b.eq {value}"));                      // the object path registers it
        }
        Arch::X86_64 => {
            emitter.instruction(&format!("cmp QWORD PTR [rbp - {TAG}], 6"));    // does the reference hold an object?
            emitter.instruction(&format!("je {value}"));                        // the object path registers it
        }
    }
    emit_reload_arguments(emitter, &[IDENTITY]);
    abi::emit_call_label(emitter, "__rt_serialize_obj_ref");
    super::emit_uncount(emitter);
    emitter.label(value);
    emit_reload_arguments(emitter, &[TAG, LOW, HIGH]);
    abi::emit_call_label(emitter, "__rt_serialize_value");
    emitter.label(done);
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
}

/// Serializes the property value already loaded in the `__rt_serialize_value` argument registers,
/// through the reference helper when the property's row says its slot stores a reference cell.
///
/// `info`, `cursor` and `object` are the enclosing walk's frame slots (AArch64 `sp`-relative,
/// x86_64 `rbp`-relative) of the property-info pointer, the row index and the object pointer.
pub(super) fn emit_property_value(
    emitter: &mut Emitter,
    info: usize,
    cursor: usize,
    object: usize,
    prefix: &str,
) {
    let plain = format!("{prefix}_plain");
    let done = format!("{prefix}_written");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction(&format!("ldr x9, [sp, #{info}]"));             // the property-info rows
            emitter.instruction(&format!("ldr x10, [sp, #{cursor}]"));          // this property's row index
            emitter.instruction("add x9, x9, x10, lsl #5");                     // row address, before the leading count word
            emitter.instruction("ldp x10, x11, [x9, #24]");                     // the slot's byte offset and its storage flags
            emitter.instruction(&format!("tst x11, #{SERPROP_REFERENCE_PROPERTY_FLAG}")); // does the slot hold a reference cell?
            emitter.instruction(&format!("b.eq {plain}"));                      // an inline value is never a reference
            emitter.instruction(&format!("ldr x9, [sp, #{object}]"));           // the object being written
            emitter.instruction("mov x3, x2");                                  // value high word
            emitter.instruction("mov x2, x1");                                  // value low word
            emitter.instruction("mov x1, x0");                                  // value tag
            emitter.instruction("ldr x0, [x9, x10]");                           // the property's reference cell
        }
        Arch::X86_64 => {
            emitter.instruction(&format!("mov r10, QWORD PTR [rbp - {cursor}]")); // this property's row index
            emitter.instruction("shl r10, 5");                                  // rows are 32 bytes wide
            emitter.instruction(&format!("add r10, QWORD PTR [rbp - {info}]")); // row address, before the leading count word
            emitter.instruction(&format!("test QWORD PTR [r10 + 32], {SERPROP_REFERENCE_PROPERTY_FLAG}")); // does the slot hold a reference cell?
            emitter.instruction(&format!("jz {plain}"));                        // an inline value is never a reference
            emitter.instruction("mov r10, QWORD PTR [r10 + 24]");               // the slot's byte offset
            emitter.instruction(&format!("add r10, QWORD PTR [rbp - {object}]")); // the slot's address in the object
            emitter.instruction("mov rcx, rdx");                                // value high word
            emitter.instruction("mov rdx, rsi");                                // value low word
            emitter.instruction("mov rsi, rdi");                                // value tag
            emitter.instruction("mov rdi, QWORD PTR [r10]");                    // the property's reference cell
        }
    }
    abi::emit_call_label(emitter, "__rt_serialize_property_reference");
    abi::emit_jump(emitter, &done);
    emitter.label(&plain);
    abi::emit_call_label(emitter, "__rt_serialize_value");
    emitter.label(&done);
}
