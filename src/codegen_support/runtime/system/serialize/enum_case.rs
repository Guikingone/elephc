//! Purpose:
//! Emits the serializer of enum cases, whose wire form names the case: `E:<n>:"Class:CASE";`.
//!
//! Called from:
//! - `super::emit_serialize()`, and the object serializer before it writes an `O:` envelope.
//!
//! Key details:
//! - Enum-ness and the case name come from the per-class enum tables of `objects::enum_debug`.
//! - The case was numbered by the caller like any other object, so a repeated case is `r:<n>;`.

use crate::codegen_support::platform::Arch;
use crate::codegen_support::{abi, emit::Emitter};

/// Frame slot of the enum case object.
const OBJECT: usize = 8;
/// Frame slots of the class-name pair.
const CLASS_PTR: usize = 16;
const CLASS_LEN: usize = 24;
/// Frame slots of the case-name pair.
const CASE_PTR: usize = 32;
const CASE_LEN: usize = 40;
/// Frame size of the helper.
const FRAME: usize = 64;

/// Writes the object as an enum case and returns from the object serializer when it is one.
///
/// Runs inside the object serializer's frame, whose object slot is `[sp]` / `[rbp - 8]` and whose
/// class-id slot is `[sp, #8]` / `[rbp - 16]`; the class id is back in `x1` / `rax` afterwards.
pub(super) fn emit_probe(emitter: &mut Emitter) {
    let ordinary = "__rt_serialize_not_an_enum";
    match emitter.target.arch {
        Arch::AArch64 => emitter.instruction("ldr x0, [sp]"),                   // the object being written
        Arch::X86_64 => emitter.instruction("mov rdi, QWORD PTR [rbp - 8]"),    // the object being written
    }
    abi::emit_call_label(emitter, "__rt_obj_enum_kind");
    abi::emit_branch_if_int_result_zero(emitter, ordinary);
    match emitter.target.arch {
        Arch::AArch64 => emitter.instruction("ldr x0, [sp]"),                   // the enum case
        Arch::X86_64 => emitter.instruction("mov rdi, QWORD PTR [rbp - 8]"),    // the enum case
    }
    abi::emit_call_label(emitter, "__rt_serialize_enum_case");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("ldp x29, x30, [sp, #80]");                     // restore the enclosing object serializer's frame
            emitter.instruction("add sp, sp, #96");                             // release its scratch
        }
        Arch::X86_64 => emitter.instruction("leave"),                           // restore the enclosing object serializer's frame
    }
    abi::emit_return(emitter);
    emitter.label(ordinary);
    match emitter.target.arch {
        Arch::AArch64 => emitter.instruction("ldr x1, [sp, #8]"),               // the class id the ordinary path reads
        Arch::X86_64 => emitter.instruction("mov rax, QWORD PTR [rbp - 16]"),   // the class id the ordinary path reads
    }
}

/// Emits `__rt_serialize_enum_case`. Input: the case object in the first integer argument register.
pub(super) fn emit(emitter: &mut Emitter) {
    let object = abi::int_arg_reg_name(emitter.target, 0);
    let result = abi::int_result_reg(emitter);
    let scratch = abi::secondary_scratch_reg(emitter);
    emitter.blank();
    emitter.comment("--- runtime: serialize_enum_case ---");
    emitter.label_global("__rt_serialize_enum_case");
    abi::emit_frame_prologue(emitter, FRAME);
    abi::store_at_offset(emitter, object, OBJECT);
    abi::emit_load_from_address(emitter, result, object, 0);
    abi::emit_symbol_address(emitter, scratch, "_class_name_entries");
    match emitter.target.arch {
        Arch::AArch64 => emitter.instruction(&format!("add {scratch}, {scratch}, {result}, lsl #4")), // this class's (pointer, length) entry
        Arch::X86_64 => {
            emitter.instruction(&format!("shl {result}, 4"));                   // entries are 16 bytes wide
            emitter.instruction(&format!("add {scratch}, {result}"));           // this class's (pointer, length) entry
        }
    }
    abi::emit_load_from_address(emitter, result, scratch, 0);
    abi::store_at_offset(emitter, result, CLASS_PTR);
    abi::emit_load_from_address(emitter, result, scratch, 8);
    abi::store_at_offset(emitter, result, CLASS_LEN);
    abi::load_at_offset(emitter, object, OBJECT);
    abi::emit_call_label(emitter, "__rt_obj_enum_case_name");
    let length = match emitter.target.arch {
        Arch::AArch64 => "x1",
        Arch::X86_64 => "rdx",
    };
    abi::store_at_offset(emitter, result, CASE_PTR);
    abi::store_at_offset(emitter, length, CASE_LEN);

    super::emit_append_literal(emitter, b"E:", "the enum prefix");
    abi::load_at_offset(emitter, result, CLASS_LEN);
    abi::load_at_offset(emitter, scratch, CASE_LEN);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction(&format!("add {result}, {result}, {scratch}")); // both names
            emitter.instruction(&format!("add {result}, {result}, #1"));        // and the colon between them
        }
        Arch::X86_64 => emitter.instruction(&format!("lea {result}, [{result} + {scratch} + 1]")), // both names and the colon between them
    }
    abi::emit_call_label(emitter, "__rt_serialize_uint");
    super::emit_append_literal(emitter, b":\"", "the enum name open quote");
    emit_append_slot(emitter, CLASS_PTR, CLASS_LEN);
    super::emit_append_literal(emitter, b":", "the class and case separator");
    emit_append_slot(emitter, CASE_PTR, CASE_LEN);
    super::emit_append_literal(emitter, b"\";", "the enum name close");
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
}

/// Appends the string whose pointer and length are in two frame slots.
fn emit_append_slot(emitter: &mut Emitter, pointer: usize, length: usize) {
    let first = abi::int_arg_reg_name(emitter.target, 0);
    let second = abi::int_arg_reg_name(emitter.target, 1);
    abi::load_at_offset(emitter, first, pointer);
    abi::load_at_offset(emitter, second, length);
    abi::emit_call_label(emitter, "__rt_ser_append");
}
