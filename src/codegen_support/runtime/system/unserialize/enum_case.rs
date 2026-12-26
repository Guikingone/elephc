//! Purpose:
//! Emits the resolution of `E:<n>:"Class:CASE";` records: which enum case a wire name means, the
//! warnings php raises when it means none, and the refusal of an `O:` envelope naming an enum.
//!
//! Called from:
//! - The target-specific preflight validators, which check every record before anything decodes.
//! - The target-specific decoders, which fetch the case singleton.
//! - `super::refused_classes`, for the `O:` refusal.
//!
//! Key details:
//! - The per-program `_unser_enums` table lists every enum with its constants; a constant that is
//!   not a case has a null singleton slot, so php's two messages stay distinct.
//! - Enum names compare case-insensitively, case names exactly, as in php.
//! - The singleton comes from the same slot and materializer every `Enum::CASE` read uses, so an
//!   unserialized case is identical to the case.

use crate::codegen_support::platform::Arch;
use crate::codegen_support::runtime::data::{
    UNSER_ENUM_CLASS, UNSER_ENUM_INVALID, UNSER_ENUM_NOT_CASE, UNSER_ENUM_NOT_ENUM,
    UNSER_ENUM_NOT_FOUND, UNSER_ENUM_NO_COLON, UNSER_ENUM_SEPARATOR, UNSER_ENUM_UNDEFINED,
    UNSER_ENUM_WARNING,
};
use crate::codegen_support::{abi, emit::Emitter};

/// Byte size of one `_unser_enums` row and of one constant row.
const ROW_BYTES: usize = 32;

/// Emits the enum lookup, the record resolver and the `O:` refusal.
pub(super) fn emit(emitter: &mut Emitter) {
    emit_find(emitter);
    emit_resolve(emitter);
    emit_refuse(emitter);
}

/// The registers the runtime string comparisons read: left pointer, left length, right pointer,
/// right length.
fn compare_registers(emitter: &Emitter) -> [&'static str; 4] {
    match emitter.target.arch {
        Arch::AArch64 => ["x1", "x2", "x3", "x4"],
        Arch::X86_64 => ["rdi", "rsi", "rdx", "rcx"],
    }
}

/// Adds an immediate to a frame slot.
fn emit_advance_slot(emitter: &mut Emitter, slot: usize, amount: i64) {
    let scratch = abi::secondary_scratch_reg(emitter);
    abi::load_at_offset(emitter, scratch, slot);
    match (emitter.target.arch, amount < 0) {
        (Arch::AArch64, false) => emitter.instruction(&format!("add {scratch}, {scratch}, #{amount}")), // step forward
        (Arch::AArch64, true) => emitter.instruction(&format!("sub {scratch}, {scratch}, #{}", -amount)), // step back
        (Arch::X86_64, _) => emitter.instruction(&format!("add {scratch}, {amount}")), // step by the signed amount
    }
    abi::store_at_offset(emitter, scratch, slot);
}

/// Loads the row in `row` as the right operand and the pair in `pointer`/`length` as the left one,
/// then leaves for `next` when their lengths differ.
fn emit_load_comparison(emitter: &mut Emitter, row: usize, pointer: usize, length: usize, next: &str) {
    let [left, left_length, right, right_length] = compare_registers(emitter);
    let scratch = abi::secondary_scratch_reg(emitter);
    abi::load_at_offset(emitter, scratch, row);
    abi::emit_load_from_address(emitter, right, scratch, 0);
    abi::emit_load_from_address(emitter, right_length, scratch, 8);
    abi::load_at_offset(emitter, left, pointer);
    abi::load_at_offset(emitter, left_length, length);
    emitter.instruction(&format!("cmp {left_length}, {right_length}"));         // names of different lengths cannot match
    match emitter.target.arch {
        Arch::AArch64 => emitter.instruction(&format!("b.ne {next}")),          // skip the byte comparison
        Arch::X86_64 => emitter.instruction(&format!("jne {next}")),            // skip the byte comparison
    }
}

/// Emits `__rt_unser_enum_find`: the `_unser_enums` row of a wire class name, or zero.
///
/// Input: name pointer and length in the first two integer argument registers.
fn emit_find(emitter: &mut Emitter) {
    const NAME: usize = 8;
    const LENGTH: usize = 16;
    const LEFT: usize = 24;
    const ROW: usize = 32;
    const FRAME: usize = 48;
    let result = abi::int_result_reg(emitter);
    emitter.blank();
    emitter.comment("--- runtime: find the enum a serialized name means ---");
    emitter.label_global("__rt_unser_enum_find");
    abi::emit_frame_prologue(emitter, FRAME);
    abi::store_at_offset(emitter, abi::int_arg_reg_name(emitter.target, 0), NAME);
    abi::store_at_offset(emitter, abi::int_arg_reg_name(emitter.target, 1), LENGTH);
    abi::emit_load_symbol_to_reg(emitter, result, "_unser_enum_count", 0);
    abi::store_at_offset(emitter, result, LEFT);
    abi::emit_symbol_address(emitter, result, "_unser_enums");
    abi::store_at_offset(emitter, result, ROW);
    emitter.label("__rt_unser_enum_find_loop");
    abi::load_at_offset(emitter, result, LEFT);
    abi::emit_branch_if_int_result_zero(emitter, "__rt_unser_enum_find_done");
    emit_load_comparison(emitter, ROW, NAME, LENGTH, "__rt_unser_enum_find_next");
    abi::emit_call_label(emitter, "__rt_strcasecmp");
    abi::emit_branch_if_int_result_zero(emitter, "__rt_unser_enum_find_match");
    emitter.label("__rt_unser_enum_find_next");
    emit_advance_slot(emitter, ROW, ROW_BYTES as i64);
    emit_advance_slot(emitter, LEFT, -1);
    abi::emit_jump(emitter, "__rt_unser_enum_find_loop");
    emitter.label("__rt_unser_enum_find_match");
    abi::load_at_offset(emitter, result, ROW);
    emitter.label("__rt_unser_enum_find_done");
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
}

/// Appends a constant diagnostic piece, or dispatches the whole warning when it is the last one.
fn emit_warning_piece(emitter: &mut Emitter, symbol: &str, text: &str, last: bool) {
    let (pointer, length) = warning_registers(emitter);
    abi::emit_symbol_address(emitter, pointer, symbol);
    abi::emit_load_int_immediate(emitter, length, text.len() as i64);
    abi::emit_call_label(emitter, if last { "__rt_diag_warning" } else { "__rt_diag_warning_fragment" });
}

/// Appends the string held in two frame slots to the pending warning.
fn emit_warning_slot(emitter: &mut Emitter, pointer_slot: usize, length_slot: usize) {
    let (pointer, length) = warning_registers(emitter);
    abi::load_at_offset(emitter, pointer, pointer_slot);
    abi::load_at_offset(emitter, length, length_slot);
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");
}

/// The pointer and length registers the diagnostic dispatcher reads.
fn warning_registers(emitter: &Emitter) -> (&'static str, &'static str) {
    match emitter.target.arch {
        Arch::AArch64 => ("x1", "x2"),
        Arch::X86_64 => ("rdi", "rsi"),
    }
}

/// Emits `__rt_unser_enum_resolve(name, length, fetch)`.
///
/// With `fetch` zero it checks the record: 0 when it names a case, 1 or 2 after raising php's
/// warning, 1 when php reports the error at the record's start and 2 when it reports it past the
/// record. With `fetch` nonzero the record was checked before, and the result is the borrowed case
/// object, created on first use.
fn emit_resolve(emitter: &mut Emitter) {
    const NAME: usize = 8;
    const LENGTH: usize = 16;
    const FETCH: usize = 24;
    const CLASS_LENGTH: usize = 32;
    const CASE: usize = 40;
    const CASE_LENGTH: usize = 48;
    const ROW: usize = 56;
    const LEFT: usize = 64;
    const FRAME: usize = 96;
    let result = abi::int_result_reg(emitter);
    let scratch = abi::secondary_scratch_reg(emitter);
    let first = abi::int_arg_reg_name(emitter.target, 0);
    let second = abi::int_arg_reg_name(emitter.target, 1);
    let done = "__rt_unser_enum_resolve_done";
    emitter.blank();
    emitter.comment("--- runtime: resolve a serialized enum case ---");
    emitter.label_global("__rt_unser_enum_resolve");
    abi::emit_frame_prologue(emitter, FRAME);
    abi::store_at_offset(emitter, first, NAME);
    abi::store_at_offset(emitter, second, LENGTH);
    abi::store_at_offset(emitter, abi::int_arg_reg_name(emitter.target, 2), FETCH);

    // -- the first colon separates the class from the case --
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("mov x9, #0");                                  // bytes of the class name so far
            emitter.label("__rt_unser_enum_colon");
            emitter.instruction("cmp x9, x1");                                  // the whole name read?
            emitter.instruction("b.hs __rt_unser_enum_no_colon");               // it names no case
            emitter.instruction("ldrb w10, [x0, x9]");                          // next byte of the name
            emitter.instruction("cmp w10, #58");                                // the separator?
            emitter.instruction("b.eq __rt_unser_enum_split");                  // both names are known
            emitter.instruction("add x9, x9, #1");                              // one more class-name byte
            emitter.instruction("b __rt_unser_enum_colon");                     // keep looking
            emitter.label("__rt_unser_enum_split");
            abi::store_at_offset(emitter, "x9", CLASS_LENGTH);
            emitter.instruction("add x10, x9, #1");                             // skip the colon
            emitter.instruction("sub x11, x1, x10");                            // case-name length
            emitter.instruction("add x10, x0, x10");                            // case-name bytes
            abi::store_at_offset(emitter, "x10", CASE);
            abi::store_at_offset(emitter, "x11", CASE_LENGTH);
        }
        Arch::X86_64 => {
            emitter.instruction("xor ecx, ecx");                                // bytes of the class name so far
            emitter.label("__rt_unser_enum_colon");
            emitter.instruction("cmp rcx, rsi");                                // the whole name read?
            emitter.instruction("jae __rt_unser_enum_no_colon");                // it names no case
            emitter.instruction("cmp BYTE PTR [rdi + rcx], 58");                // the separator?
            emitter.instruction("je __rt_unser_enum_split");                    // both names are known
            emitter.instruction("add rcx, 1");                                  // one more class-name byte
            emitter.instruction("jmp __rt_unser_enum_colon");                   // keep looking
            emitter.label("__rt_unser_enum_split");
            abi::store_at_offset(emitter, "rcx", CLASS_LENGTH);
            emitter.instruction("lea r10, [rdi + rcx + 1]");                    // case-name bytes, past the colon
            emitter.instruction("sub rsi, rcx");                                // bytes from the colon on
            emitter.instruction("sub rsi, 1");                                  // case-name length
            abi::store_at_offset(emitter, "r10", CASE);
            abi::store_at_offset(emitter, "rsi", CASE_LENGTH);
        }
    }
    abi::load_at_offset(emitter, first, NAME);
    abi::load_at_offset(emitter, second, CLASS_LENGTH);
    abi::emit_call_label(emitter, "__rt_unser_enum_find");
    abi::emit_branch_if_int_result_zero(emitter, "__rt_unser_enum_unknown");

    // -- find the constant of that name --
    abi::emit_load_from_address(emitter, scratch, result, 16);
    abi::store_at_offset(emitter, scratch, ROW);
    abi::emit_load_from_address(emitter, scratch, result, 24);
    abi::store_at_offset(emitter, scratch, LEFT);
    emitter.label("__rt_unser_enum_constants");
    abi::load_at_offset(emitter, result, LEFT);
    abi::emit_branch_if_int_result_zero(emitter, "__rt_unser_enum_undefined_constant");
    emit_load_comparison(emitter, ROW, CASE, CASE_LENGTH, "__rt_unser_enum_next_constant");
    abi::emit_call_label(emitter, "__rt_str_eq");
    abi::emit_branch_if_int_result_nonzero(emitter, "__rt_unser_enum_constant");
    emitter.label("__rt_unser_enum_next_constant");
    emit_advance_slot(emitter, ROW, ROW_BYTES as i64);
    emit_advance_slot(emitter, LEFT, -1);
    abi::emit_jump(emitter, "__rt_unser_enum_constants");

    // -- a case has a singleton slot --
    emitter.label("__rt_unser_enum_constant");
    abi::load_at_offset(emitter, scratch, ROW);
    abi::emit_load_from_address(emitter, result, scratch, 16);
    abi::emit_branch_if_int_result_zero(emitter, "__rt_unser_enum_other_constant");
    abi::load_at_offset(emitter, result, FETCH);
    abi::emit_branch_if_int_result_zero(emitter, done);
    abi::load_at_offset(emitter, scratch, ROW);
    abi::emit_load_from_address(emitter, scratch, scratch, 24);
    abi::emit_call_reg(emitter, scratch);
    abi::load_at_offset(emitter, scratch, ROW);
    abi::emit_load_from_address(emitter, scratch, scratch, 16);
    abi::emit_load_from_address(emitter, result, scratch, 0);
    abi::emit_jump(emitter, done);

    // -- php's warnings, in the order php tests for them --
    emitter.label("__rt_unser_enum_no_colon");
    emit_warning_piece(emitter, "_unser_enum_invalid", UNSER_ENUM_INVALID, false);
    emit_warning_slot(emitter, NAME, LENGTH);
    emit_warning_piece(emitter, "_unser_enum_no_colon", UNSER_ENUM_NO_COLON, true);
    abi::emit_jump(emitter, "__rt_unser_enum_fail_start");

    emitter.label("__rt_unser_enum_unknown");
    abi::emit_load_symbol_to_reg(emitter, result, "_class_gc_desc_count", 0);
    abi::store_at_offset(emitter, result, LEFT);
    abi::emit_symbol_address(emitter, result, "_class_name_entries");
    abi::store_at_offset(emitter, result, ROW);
    emitter.label("__rt_unser_enum_classes");
    abi::load_at_offset(emitter, result, LEFT);
    abi::emit_branch_if_int_result_zero(emitter, "__rt_unser_enum_no_class");
    emit_load_comparison(emitter, ROW, NAME, CLASS_LENGTH, "__rt_unser_enum_next_class");
    abi::emit_call_label(emitter, "__rt_strcasecmp");
    abi::emit_branch_if_int_result_zero(emitter, "__rt_unser_enum_plain_class");
    emitter.label("__rt_unser_enum_next_class");
    emit_advance_slot(emitter, ROW, 16);
    emit_advance_slot(emitter, LEFT, -1);
    abi::emit_jump(emitter, "__rt_unser_enum_classes");
    emitter.label("__rt_unser_enum_plain_class");
    abi::load_at_offset(emitter, scratch, ROW);
    abi::emit_load_from_address(emitter, result, scratch, 0);
    abi::store_at_offset(emitter, result, NAME);
    emit_warning_piece(emitter, "_unser_enum_class", UNSER_ENUM_CLASS, false);
    emit_warning_slot(emitter, NAME, CLASS_LENGTH);
    emit_warning_piece(emitter, "_unser_enum_not_enum", UNSER_ENUM_NOT_ENUM, true);
    abi::emit_jump(emitter, "__rt_unser_enum_fail_start");
    emitter.label("__rt_unser_enum_no_class");
    emit_warning_piece(emitter, "_unser_enum_class", UNSER_ENUM_CLASS, false);
    emit_warning_slot(emitter, NAME, CLASS_LENGTH);
    emit_warning_piece(emitter, "_unser_enum_not_found", UNSER_ENUM_NOT_FOUND, true);
    emitter.label("__rt_unser_enum_fail_start");
    abi::emit_load_int_immediate(emitter, result, 1);
    abi::emit_jump(emitter, done);

    emitter.label("__rt_unser_enum_undefined_constant");
    emit_warning_piece(emitter, "_unser_enum_undefined", UNSER_ENUM_UNDEFINED, false);
    emit_warning_slot(emitter, NAME, CLASS_LENGTH);
    emit_warning_piece(emitter, "_unser_enum_separator", UNSER_ENUM_SEPARATOR, false);
    emit_warning_slot(emitter, CASE, CASE_LENGTH);
    emit_warning_piece(emitter, "_unser_error_newline", "\n", true);
    abi::emit_jump(emitter, "__rt_unser_enum_fail_end");
    emitter.label("__rt_unser_enum_other_constant");
    emit_warning_piece(emitter, "_unser_enum_warning", UNSER_ENUM_WARNING, false);
    emit_warning_slot(emitter, NAME, CLASS_LENGTH);
    emit_warning_piece(emitter, "_unser_enum_separator", UNSER_ENUM_SEPARATOR, false);
    emit_warning_slot(emitter, CASE, CASE_LENGTH);
    emit_warning_piece(emitter, "_unser_enum_not_case", UNSER_ENUM_NOT_CASE, true);
    emitter.label("__rt_unser_enum_fail_end");
    abi::emit_load_int_immediate(emitter, result, 2);
    emitter.label(done);
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
}

/// Emits `__rt_unser_refuse_enum`: throws php's Error when an `O:` envelope names an enum.
///
/// Input: name pointer and length in the first two integer argument registers.
fn emit_refuse(emitter: &mut Emitter) {
    const FRAME: usize = 16;
    let result = abi::int_result_reg(emitter);
    emitter.blank();
    emitter.comment("--- runtime: refuse an object envelope naming an enum ---");
    emitter.label_global("__rt_unser_refuse_enum");
    abi::emit_frame_prologue(emitter, FRAME);
    abi::emit_call_label(emitter, "__rt_unser_enum_find");
    abi::emit_branch_if_int_result_zero(emitter, "__rt_unser_refuse_enum_done");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction(&format!("ldp x1, x2, [{result}]"));            // name the enum as declared
        }
        Arch::X86_64 => {
            emitter.instruction(&format!("mov rdx, QWORD PTR [{result} + 8]")); // the declared name's length
            emitter.instruction(&format!("mov rax, QWORD PTR [{result}]"));     // name the enum as declared
        }
    }
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_jump(emitter, "__rt_throw_enum_instantiation_name");
    emitter.label("__rt_unser_refuse_enum_done");
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
}
