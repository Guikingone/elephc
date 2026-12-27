//! Purpose:
//! Emits the runtime side of php's `Unsupported operand types: <left> <op> <right>` `TypeError` for
//! an arithmetic operand that is a string with no numeric prefix at all (`"abc" + 1`), plus the
//! slow-path operand check the mixed numeric helpers call for string operands.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via
//!   `crate::codegen_support::runtime::arrays`.
//!
//! Key details:
//! - The message is built here, once, from the two boxed operands: both operand types are named
//!   by their php type (`string`, `int`, `float`, `bool`, `null`, `array`, `object`, ...), the
//!   way php-src's `zend_binop_error` names them, and the operator comes from a small code table
//!   (`0 + 1 - 2 * 3 / 4 % 5 **`).
//! - Only a string whose numeric scan finds NO prefix reaches the throw; a leading-numeric string
//!   only warns (see `mixed_numeric_binops`). The fast paths never call into this file.
//! - The throw itself is the shared `__rt_throw_type_error_message` tail (objects/object_not_array).

use crate::codegen_support::{abi, emit::Emitter, platform::Arch};

/// php type names by Mixed runtime tag: `(tags, data symbol, text length)`.
const TYPE_NAMES: &[(&[i64], &str, usize)] = &[
    (&[0], "_unsupported_int", 3),
    (&[1], "_aggregate_string", 6),
    (&[2], "_unsupported_float", 5),
    (&[3], "_unsupported_bool", 4),
    (&[4, 5], "_aggregate_array", 5),
    (&[9], "_aggregate_resource", 8),
    (&[10], "_aggregate_closure", 7),
];

/// Operator spellings by code: `(data symbol, text length)`.
const OPERATORS: &[(&str, usize)] = &[
    ("_unsupported_op_add", 1),
    ("_unsupported_op_sub", 1),
    ("_unsupported_op_mul", 1),
    ("_unsupported_op_div", 1),
    ("_unsupported_op_mod", 1),
    ("_unsupported_op_pow", 2),
    ("_unsupported_op_and", 1),
    ("_unsupported_op_or", 1),
    ("_unsupported_op_xor", 1),
    ("_unsupported_op_shl", 2),
    ("_unsupported_op_shr", 2),
];

/// Emits `__rt_arith_type_name`, `__rt_throw_unsupported_operands`,
/// `__rt_throw_unsupported_operands_by_code` and `__rt_mixed_numeric_str_check`.
pub fn emit_arith_operand_errors(emitter: &mut Emitter) {
    emit_type_name(emitter);
    emit_throw(emitter);
    emit_by_code(emitter);
    emit_cannot_step(emitter);
    emit_str_check(emitter);
    emit_arith_operands(emitter);
    emit_arith_operands_tp(emitter);
}

/// `__rt_arith_operands_tp`: the operand check of `%`, `<<` and `>>` taking each operand as a
/// `(tag, payload)` register pair instead of a heap cell. AArch64 x0/x1 = left tag/payload,
/// x2/x3 = right tag/payload, x4 = operator code; x86_64 rdi/rsi, rdx/rcx, r8. A boxed operand is
/// tag 7 with the cell pointer as payload (the unbox peels it); a raw int, float, bool or null is
/// its own tag and bits. The two cells the shared check reads live on this helper's stack for the
/// call, so a raw scalar operand costs no allocation; the check only borrows them, and an
/// unwinding throw frees nothing here.
fn emit_arith_operands_tp(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: arith_operands_tp ---");
    emitter.label_global("__rt_arith_operands_tp");
    if emitter.target.arch == Arch::X86_64 {
        emitter.instruction("push rbp");                                        // keep the stack 16-byte aligned for the check call
        emitter.instruction("mov rbp, rsp");                                    // establish a stable helper frame pointer
        emitter.instruction("sub rsp, 64");                                     // two 24-byte cells, 16-byte aligned
        emitter.instruction("mov QWORD PTR [rbp - 24], rdi");                   // left cell: tag
        emitter.instruction("mov QWORD PTR [rbp - 16], rsi");                   // left cell: payload
        emitter.instruction("mov QWORD PTR [rbp - 8], 0");                      // left cell: second payload word
        emitter.instruction("mov QWORD PTR [rbp - 48], rdx");                   // right cell: tag
        emitter.instruction("mov QWORD PTR [rbp - 40], rcx");                   // right cell: payload
        emitter.instruction("mov QWORD PTR [rbp - 32], 0");                     // right cell: second payload word
        emitter.instruction("lea rax, [rbp - 24]");                             // the left cell
        emitter.instruction("lea rdi, [rbp - 48]");                             // the right cell
        emitter.instruction("mov rsi, r8");                                     // the operator code
        emitter.instruction("call __rt_mixed_arith_operands");                  // the shared operand check
        emitter.instruction("leave");                                           // release the helper frame
        emitter.instruction("ret");                                             // return to the lowering
        return;
    }
    emitter.instruction("sub sp, sp, #80");                                     // two 24-byte cells plus the saved frame
    emitter.instruction("stp x29, x30, [sp, #64]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #64");                                    // establish a stable helper frame pointer
    emitter.instruction("stp x0, x1, [sp]");                                    // left cell: tag, payload
    emitter.instruction("str xzr, [sp, #16]");                                  // left cell: second payload word
    emitter.instruction("stp x2, x3, [sp, #24]");                               // right cell: tag, payload
    emitter.instruction("str xzr, [sp, #40]");                                  // right cell: second payload word
    emitter.instruction("mov x0, sp");                                          // the left cell
    emitter.instruction("add x1, sp, #24");                                     // the right cell
    emitter.instruction("mov x2, x4");                                          // the operator code
    emitter.instruction("bl __rt_mixed_arith_operands");                        // the shared operand check
    emitter.instruction("ldp x29, x30, [sp, #64]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #80");                                     // release the helper frame
    emitter.instruction("ret");                                                 // return to the lowering
}

/// `__rt_mixed_arith_operands`: AArch64 x0/x1 = left/right boxes, x2 = operator code; x86_64
/// rax/rdi/rsi. Checks both operands in order (the left one first, as php converts it first):
/// warns for a leading-numeric string, throws the operand-types TypeError for an array or a
/// string with no numeric prefix; returns nothing.
fn emit_arith_operands(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: mixed_arith_operands ---");
    emitter.label_global("__rt_mixed_arith_operands");
    if emitter.target.arch == Arch::X86_64 {
        emitter.instruction("push rbp");                                        // keep the stack 16-byte aligned for the nested calls
        emitter.instruction("mov rbp, rsp");                                    // establish a stable helper frame pointer
        emitter.instruction("sub rsp, 32");                                     // slots for the boxes and the operator code
        emitter.instruction("mov QWORD PTR [rbp - 8], rax");                    // keep the left box
        emitter.instruction("mov QWORD PTR [rbp - 16], rdi");                   // keep the right box
        emitter.instruction("mov QWORD PTR [rbp - 24], rsi");                   // keep the operator code
        emitter.instruction("mov rdx, rsi");                                    // the check's operator code
        emitter.instruction("mov rsi, rdi");                                    // the check's right box
        emitter.instruction("mov rdi, rax");                                    // the check's left box (rax = the operand itself)
        emitter.instruction("call __rt_mixed_numeric_str_check");               // the left operand
        emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                   // the right operand
        emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                    // the left box
        emitter.instruction("mov rsi, QWORD PTR [rbp - 16]");                   // the right box
        emitter.instruction("mov rdx, QWORD PTR [rbp - 24]");                   // the operator code
        emitter.instruction("call __rt_mixed_numeric_str_check");               // the right operand
        emitter.instruction("leave");                                           // release the helper frame
        emitter.instruction("ret");                                             // return to the lowering
        return;
    }
    emitter.instruction("sub sp, sp, #48");                                     // allocate the helper frame
    emitter.instruction("stp x29, x30, [sp, #32]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #32");                                    // establish a stable helper frame pointer
    emitter.instruction("stp x0, x1, [sp]");                                    // keep the two boxes
    emitter.instruction("str x2, [sp, #16]");                                   // keep the operator code
    emitter.instruction("mov x3, x2");                                          // the check's operator code
    emitter.instruction("mov x2, x1");                                          // the check's right box
    emitter.instruction("mov x1, x0");                                          // the check's left box (x0 = the operand itself)
    emitter.instruction("bl __rt_mixed_numeric_str_check");                     // the left operand
    emitter.instruction("ldp x1, x2, [sp]");                                    // left and right boxes
    emitter.instruction("mov x0, x2");                                          // the right operand
    emitter.instruction("ldr x3, [sp, #16]");                                   // the operator code
    emitter.instruction("bl __rt_mixed_numeric_str_check");                     // the right operand
    emitter.instruction("ldp x29, x30, [sp, #32]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #48");                                     // release the helper frame
    emitter.instruction("ret");                                                 // return to the lowering
}

/// Names an object by its class in `__rt_arith_type_name`, up to the NUL or `#` that ends the readable
/// part of an anonymous class's name; any other tag goes on to `__rt_arith_type_name_null`.
fn emit_object_class_name(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emitter.instruction("cmp rax, 6");                                      // an object is named by its class
        emitter.instruction("jne __rt_arith_type_name_null");                   // anything else is null
        emitter.instruction("mov rax, QWORD PTR [rdi]");                        // the runtime class id
        abi::emit_load_symbol_to_reg(emitter, "r10", "_class_name_count", 0);
        emitter.instruction("cmp rax, r10");                                    // is the class id within the dense name table?
        emitter.instruction("jae __rt_arith_type_name_object");                 // a malformed id keeps the generic word
        abi::emit_symbol_address(emitter, "r10", "_class_name_entries");
        emitter.instruction("shl rax, 4");                                      // scale the class id to the 16-byte row
        emitter.instruction("mov rdi, QWORD PTR [r10 + rax]");                  // the class name
        emitter.instruction("mov r10, QWORD PTR [r10 + rax + 8]");              // and its byte length
        emitter.instruction("xor esi, esi");                                    // count the readable bytes
        emitter.label("__rt_arith_type_name_scan");
        emitter.instruction("cmp rsi, r10");                                    // the whole name was readable
        emitter.instruction("jae __rt_arith_type_name_done");                   // the name is ready
        emitter.instruction("cmp BYTE PTR [rdi + rsi], 0");                     // an anonymous class hides its site behind a NUL
        emitter.instruction("je __rt_arith_type_name_done");                    // the readable part is ready
        emitter.instruction("cmp BYTE PTR [rdi + rsi], 35");                    // and the compiler numbers it behind a `#`, which no php name holds
        emitter.instruction("je __rt_arith_type_name_done");                    // the readable part is ready
        emitter.instruction("inc rsi");                                         // one more readable byte
        emitter.instruction("jmp __rt_arith_type_name_scan");                   // look at the next one
        emitter.label("__rt_arith_type_name_object");
        abi::emit_symbol_address(emitter, "rdi", "_aggregate_object");
        abi::emit_load_int_immediate(emitter, "rsi", 6);
        emitter.instruction("jmp __rt_arith_type_name_done");                   // the generic word is ready
        return;
    }
    emitter.instruction("cmp x0, #6");                                          // an object is named by its class
    emitter.instruction("b.ne __rt_arith_type_name_null");                      // anything else is null
    emitter.instruction("ldr x11, [x1]");                                       // the runtime class id
    abi::emit_load_symbol_to_reg(emitter, "x10", "_class_name_count", 0);
    emitter.instruction("cmp x11, x10");                                        // is the class id within the dense name table?
    emitter.instruction("b.hs __rt_arith_type_name_object");                    // a malformed id keeps the generic word
    abi::emit_symbol_address(emitter, "x10", "_class_name_entries");
    emitter.instruction("add x10, x10, x11, lsl #4");                           // select the 16-byte class-name row
    emitter.instruction("ldp x3, x10, [x10]");                                  // the class name and its byte length
    emitter.instruction("mov x4, xzr");                                         // count the readable bytes
    emitter.label("__rt_arith_type_name_scan");
    emitter.instruction("cmp x4, x10");                                         // the whole name was readable
    emitter.instruction("b.hs __rt_arith_type_name_done");                      // the name is ready
    emitter.instruction("ldrb w11, [x3, x4]");                                  // the next byte of the name
    emitter.instruction("cbz w11, __rt_arith_type_name_done");                  // an anonymous class hides its site behind a NUL
    emitter.instruction("cmp w11, #35");                                        // and the compiler numbers it behind a `#`, which no php name holds
    emitter.instruction("b.eq __rt_arith_type_name_done");                      // the readable part is ready
    emitter.instruction("add x4, x4, #1");                                      // one more readable byte
    emitter.instruction("b __rt_arith_type_name_scan");                         // look at the next one
    emitter.label("__rt_arith_type_name_object");
    abi::emit_symbol_address(emitter, "x3", "_aggregate_object");
    abi::emit_load_int_immediate(emitter, "x4", 6);
    emitter.instruction("b __rt_arith_type_name_done");                         // the generic word is ready
}

/// `__rt_throw_cannot_step`: AArch64 x0 / x86_64 rax = the boxed operand of `++` or `--` that php
/// refuses, x1 / rdi = the +1/-1 delta. Raises `Cannot increment <type>` and never returns.
fn emit_cannot_step(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: throw_cannot_step ---");
    emitter.label_global("__rt_throw_cannot_step");
    let texts = [("_cannot_increment", "Cannot increment ".len()), ("_cannot_decrement", "Cannot decrement ".len())];
    if emitter.target.arch == Arch::X86_64 {
        emitter.instruction("push rbp");                                        // keep the stack 16-byte aligned for the nested calls
        emitter.instruction("mov rbp, rsp");                                    // establish a stable helper frame pointer
        emitter.instruction("sub rsp, 16");                                     // a slot for the delta
        emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                    // keep the delta
        emitter.instruction("call __rt_numeric_site_resolve");                  // the TypeError names the operator's line
        emitter.instruction("call __rt_arith_type_name");                       // rdi/rsi = the operand's type name
        abi::emit_symbol_address(emitter, "rax", texts[0].0);
        abi::emit_symbol_address(emitter, "r10", texts[1].0);
        abi::emit_load_int_immediate(emitter, "rdx", texts[0].1 as i64);
        emitter.instruction("cmp QWORD PTR [rbp - 8], 0");                      // a negative delta is a decrement
        emitter.instruction("cmovl rax, r10");                                  // both texts have the same length
        emitter.instruction("call __rt_concat");                                // the complete message
        emitter.instruction("leave");                                           // drop the helper frame
        emitter.instruction("jmp __rt_throw_type_error_message");               // throw the catchable TypeError
        return;
    }
    emitter.instruction("stp x29, x30, [sp, #-32]!");                           // keep the return address and a slot for the delta
    emitter.instruction("mov x29, sp");                                         // establish a stable helper frame pointer
    emitter.instruction("str x1, [sp, #16]");                                   // keep the delta
    emitter.instruction("bl __rt_numeric_site_resolve");                        // the TypeError names the operator's line
    emitter.instruction("bl __rt_arith_type_name");                             // x3/x4 = the operand's type name
    abi::emit_symbol_address(emitter, "x1", texts[0].0);
    abi::emit_symbol_address(emitter, "x10", texts[1].0);
    emitter.instruction("ldr x11, [sp, #16]");                                  // the saved delta
    emitter.instruction("cmp x11, #0");                                         // a negative delta is a decrement
    emitter.instruction("csel x1, x10, x1, lt");                                // both texts have the same length
    abi::emit_load_int_immediate(emitter, "x2", texts[0].1 as i64);
    emitter.instruction("bl __rt_concat");                                      // the complete message
    emitter.instruction("ldp x29, x30, [sp], #32");                             // drop the helper frame
    emitter.instruction("b __rt_throw_type_error_message");                     // throw the catchable TypeError
}

/// `__rt_arith_type_name`: AArch64 x0 = boxed Mixed, out x3/x4 = name; x86_64 rax = boxed Mixed,
/// out rdi/rsi = name (the right-operand registers of `__rt_concat`).
fn emit_type_name(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: arith_type_name ---");
    emitter.label_global("__rt_arith_type_name");
    let x86 = emitter.target.arch == Arch::X86_64;
    if x86 {
        emitter.instruction("push rbp");                                        // re-align the stack to 16 bytes for the unbox call
        emitter.instruction("mov rbp, rsp");                                    // establish a stable helper frame pointer
        emitter.instruction("call __rt_mixed_unbox");                           // rax = the runtime tag of the operand
    } else {
        emitter.instruction("stp x29, x30, [sp, #-16]!");                       // keep the return address across the unbox
        emitter.instruction("mov x29, sp");                                     // establish a stable helper frame pointer
        emitter.instruction("bl __rt_mixed_unbox");                             // x0 = the runtime tag of the operand
    }
    for (index, (tags, _, _)) in TYPE_NAMES.iter().enumerate() {
        for tag in *tags {
            if x86 {
                emitter.instruction(&format!("cmp rax, {tag}"));                // is this the operand's tag?
                emitter.instruction(&format!("je __rt_arith_type_name_{index}")); // name it
            } else {
                emitter.instruction(&format!("cmp x0, #{tag}"));                // is this the operand's tag?
                emitter.instruction(&format!("b.eq __rt_arith_type_name_{index}")); // name it
            }
        }
    }
    emit_object_class_name(emitter);
    let (ptr, len) = if x86 { ("rdi", "rsi") } else { ("x3", "x4") };
    emitter.label("__rt_arith_type_name_null");
    abi::emit_symbol_address(emitter, ptr, "_unsupported_null");
    abi::emit_load_int_immediate(emitter, len, 4);
    emitter.instruction(if x86 { "jmp __rt_arith_type_name_done" } else { "b __rt_arith_type_name_done" }); // anything else is null
    for (index, (_, symbol, length)) in TYPE_NAMES.iter().enumerate() {
        emitter.label(&format!("__rt_arith_type_name_{index}"));
        abi::emit_symbol_address(emitter, ptr, symbol);
        abi::emit_load_int_immediate(emitter, len, *length as i64);
        emitter.instruction(if x86 { "jmp __rt_arith_type_name_done" } else { "b __rt_arith_type_name_done" }); // the name is ready
    }
    emitter.label("__rt_arith_type_name_done");
    if x86 {
        emitter.instruction("pop rbp");                                         // restore the caller frame pointer
    } else {
        emitter.instruction("ldp x29, x30, [sp], #16");                         // restore the return address
    }
    emitter.instruction("ret");                                                 // return the type name
}

/// `__rt_throw_unsupported_operands`: AArch64 x0/x1 = the two boxed operands, x2/x3 = the operator
/// text; x86_64 rax/rdi = the boxed operands, rsi/rdx = the operator text. Never returns.
fn emit_throw(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: throw_unsupported_operands ---");
    emitter.label_global("__rt_throw_unsupported_operands");
    let prefix_len = "Unsupported operand types: ".len() as i64;
    if emitter.target.arch == Arch::X86_64 {
        emitter.instruction("xor ecx, ecx");                                    // no left pin to release
        emitter.instruction("xor r8d, r8d");                                    // no right pin to release
        emitter.instruction("jmp __rt_throw_unsupported_operands_pinned");      // a label owned by a global is never entered by fallthrough
        emitter.label_global("__rt_throw_unsupported_operands_pinned");
        emitter.instruction("push rbp");                                        // keep the stack 16-byte aligned for the nested calls
        emitter.instruction("mov rbp, rsp");                                    // establish a stable helper frame pointer
        emitter.instruction("sub rsp, 96");                                     // slots for the boxes, the operator, both type names and the two pins
        emitter.instruction("mov QWORD PTR [rbp - 72], rcx");                   // left pin (0 when none): pins live in this frame, never in shared state
        emitter.instruction("mov QWORD PTR [rbp - 80], r8");                    // right pin (0 when none)
        emitter.instruction("mov QWORD PTR [rbp - 8], rax");                    // keep the left box
        emitter.instruction("mov QWORD PTR [rbp - 16], rdi");                   // keep the right box
        emitter.instruction("mov QWORD PTR [rbp - 24], rsi");                   // keep the operator pointer
        emitter.instruction("mov QWORD PTR [rbp - 32], rdx");                   // keep the operator length
        emitter.instruction("call __rt_numeric_site_resolve");                  // the TypeError names the numeric call site's line
        emitter.instruction("call __rt_arith_type_name");                       // rdi/rsi = the left operand's type name
        emitter.instruction("mov QWORD PTR [rbp - 40], rdi");                   // keep the left type name
        emitter.instruction("mov QWORD PTR [rbp - 48], rsi");                   // and its length
        emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                   // the right box
        emitter.instruction("call __rt_arith_type_name");                       // rdi/rsi = the right operand's type name
        emitter.instruction("mov QWORD PTR [rbp - 56], rdi");                   // keep the right type name
        emitter.instruction("mov QWORD PTR [rbp - 64], rsi");                   // and its length
        abi::emit_symbol_address(emitter, "rax", "_unsupported_operands_prefix");
        abi::emit_load_int_immediate(emitter, "rdx", prefix_len);
        emitter.instruction("mov rdi, QWORD PTR [rbp - 40]");                   // the left type name
        emitter.instruction("mov rsi, QWORD PTR [rbp - 48]");                   // and its length
        emitter.instruction("call __rt_concat");                                // `Unsupported operand types: <left>`
        abi::emit_symbol_address(emitter, "rdi", "_unsupported_space");
        abi::emit_load_int_immediate(emitter, "rsi", 1);
        emitter.instruction("call __rt_concat");                                // ` `
        emitter.instruction("mov rdi, QWORD PTR [rbp - 24]");                   // the operator text
        emitter.instruction("mov rsi, QWORD PTR [rbp - 32]");                   // and its length
        emitter.instruction("call __rt_concat");                                // `<left> <op>`
        abi::emit_symbol_address(emitter, "rdi", "_unsupported_space");
        abi::emit_load_int_immediate(emitter, "rsi", 1);
        emitter.instruction("call __rt_concat");                                // ` `
        emitter.instruction("mov rdi, QWORD PTR [rbp - 56]");                   // the right type name
        emitter.instruction("mov rsi, QWORD PTR [rbp - 64]");                   // and its length
        emitter.instruction("call __rt_concat");                                // the complete message
        emitter.instruction("mov QWORD PTR [rbp - 8], rax");                            // keep the message while the numeric helper's pins are released
        emitter.instruction("mov QWORD PTR [rbp - 16], rdx");                           // and its length
        emitter.instruction("mov rax, QWORD PTR [rbp - 72]");                   // the left pin (0 when none)
        emitter.instruction("test rax, rax");                                   // pinned?
        emitter.instruction("jz __rt_throw_unsupported_left_unpinned");         // none
        emitter.instruction("call __rt_decref_mixed");                          // release the left pin
        emitter.label("__rt_throw_unsupported_left_unpinned");
        emitter.instruction("mov rax, QWORD PTR [rbp - 80]");                   // the right pin (0 when none)
        emitter.instruction("test rax, rax");                                   // pinned?
        emitter.instruction("jz __rt_throw_unsupported_right_unpinned");        // none
        emitter.instruction("call __rt_decref_mixed");                          // release the right pin
        emitter.label("__rt_throw_unsupported_right_unpinned");
        emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                            // the message
        emitter.instruction("mov rdx, QWORD PTR [rbp - 16]");                           // and its length
        emitter.instruction("leave");                                           // drop the helper frame
        emitter.instruction("jmp __rt_throw_type_error_message");               // throw the catchable TypeError
        return;
    }
    emitter.instruction("mov x4, xzr");                                         // no left pin to release
    emitter.instruction("mov x5, xzr");                                         // no right pin to release
    emitter.instruction("b __rt_throw_unsupported_operands_pinned");            // a label owned by a global is never entered by fallthrough
    emitter.label_global("__rt_throw_unsupported_operands_pinned");
    emitter.instruction("sub sp, sp, #96");                                     // frame for the boxes, the operator, both type names and the two pins
    emitter.instruction("stp x29, x30, [sp, #80]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #80");                                    // establish a stable helper frame pointer
    emitter.instruction("stp x0, x1, [sp]");                                    // keep the two boxes
    emitter.instruction("stp x2, x3, [sp, #16]");                               // keep the operator text
    emitter.instruction("stp x4, x5, [sp, #64]");                               // keep the pins (0 when none): they live in this frame, never in shared state
    emitter.instruction("bl __rt_numeric_site_resolve");                        // the TypeError names the numeric call site's line
    emitter.instruction("bl __rt_arith_type_name");                             // x3/x4 = the left operand's type name
    emitter.instruction("stp x3, x4, [sp, #32]");                               // keep the left type name
    emitter.instruction("ldr x0, [sp, #8]");                                    // the right box
    emitter.instruction("bl __rt_arith_type_name");                             // x3/x4 = the right operand's type name
    emitter.instruction("stp x3, x4, [sp, #48]");                               // keep the right type name
    abi::emit_symbol_address(emitter, "x1", "_unsupported_operands_prefix");
    abi::emit_load_int_immediate(emitter, "x2", prefix_len);
    emitter.instruction("ldp x3, x4, [sp, #32]");                               // the left type name
    emitter.instruction("bl __rt_concat");                                      // `Unsupported operand types: <left>`
    abi::emit_symbol_address(emitter, "x3", "_unsupported_space");
    abi::emit_load_int_immediate(emitter, "x4", 1);
    emitter.instruction("bl __rt_concat");                                      // ` `
    emitter.instruction("ldp x3, x4, [sp, #16]");                               // the operator text
    emitter.instruction("bl __rt_concat");                                      // `<left> <op>`
    abi::emit_symbol_address(emitter, "x3", "_unsupported_space");
    abi::emit_load_int_immediate(emitter, "x4", 1);
    emitter.instruction("bl __rt_concat");                                      // ` `
    emitter.instruction("ldp x3, x4, [sp, #48]");                               // the right type name
    emitter.instruction("bl __rt_concat");                                      // the complete message
    emitter.instruction("stp x1, x2, [sp]");                                    // keep the message while the numeric helper's pins are released
    emitter.instruction("ldr x0, [sp, #64]");                                   // the left pin (0 when none)
    emitter.instruction("cbz x0, __rt_throw_unsupported_left_unpinned");        // none
    emitter.instruction("bl __rt_decref_mixed");                                // release the left pin
    emitter.label("__rt_throw_unsupported_left_unpinned");
    emitter.instruction("ldr x0, [sp, #72]");                                   // the right pin (0 when none)
    emitter.instruction("cbz x0, __rt_throw_unsupported_right_unpinned");       // none
    emitter.instruction("bl __rt_decref_mixed");                                // release the right pin
    emitter.label("__rt_throw_unsupported_right_unpinned");
    emitter.instruction("ldp x1, x2, [sp]");                                    // the message
    emitter.instruction("ldp x29, x30, [sp, #80]");                             // drop the helper frame
    emitter.instruction("add sp, sp, #96");                                     // release it
    emitter.instruction("b __rt_throw_type_error_message");                     // throw the catchable TypeError
}

/// `__rt_throw_unsupported_operands_by_code`: the same input with an operator CODE in x2 / rsi
/// (0 `+`, 1 `-`, 2 `*`, 3 `/`, 4 `%`, 5 `**`) instead of the operator text. Never returns.
fn emit_by_code(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: throw_unsupported_operands_by_code ---");
    emitter.label_global("__rt_throw_unsupported_operands_by_code");
    let pinned_entry = "__rt_throw_unsupported_operands_by_code_pinned";
    if emitter.target.arch == Arch::X86_64 {
        emitter.instruction("xor ecx, ecx");                                    // no left pin
        emitter.instruction("xor r8d, r8d");                                    // no right pin
        emitter.instruction("jmp __rt_throw_unsupported_operands_by_code_pinned"); // enter the pinned form
    } else {
        emitter.instruction("mov x4, xzr");                                     // no left pin
        emitter.instruction("mov x5, xzr");                                     // no right pin
        emitter.instruction("b __rt_throw_unsupported_operands_by_code_pinned"); // enter the pinned form
    }
    emitter.label_global(pinned_entry);
    let x86 = emitter.target.arch == Arch::X86_64;
    let (code, ptr, len) = if x86 { ("rsi", "rsi", "rdx") } else { ("x2", "x2", "x3") };
    for (index, (symbol, length)) in OPERATORS.iter().enumerate() {
        if x86 {
            emitter.instruction(&format!("cmp {code}, {index}"));               // is this the operator code?
            emitter.instruction(&format!("jne __rt_unsupported_by_code_next_{index}")); // try the next code
        } else {
            emitter.instruction(&format!("cmp {code}, #{index}"));              // is this the operator code?
            emitter.instruction(&format!("b.ne __rt_unsupported_by_code_next_{index}")); // try the next code
        }
        abi::emit_symbol_address(emitter, ptr, symbol);
        abi::emit_load_int_immediate(emitter, len, *length as i64);
        emitter.instruction(if x86 { "jmp __rt_throw_unsupported_operands_pinned" } else { "b __rt_throw_unsupported_operands_pinned" }); // throw with the operator text, pins in x4/x5 (rcx/r8)
        emitter.label(&format!("__rt_unsupported_by_code_next_{index}"));
    }
    emitter.instruction(if x86 { "jmp __rt_throw_unsupported_operands_pinned" } else { "b __rt_throw_unsupported_operands_pinned" }); // an unknown code keeps whatever text the caller left
}

/// `__rt_mixed_numeric_str_check`: AArch64 x0 = the operand to check, x1/x2 = the left/right boxed
/// operands, x3 = the operator code; x86_64 rax / rdi / rsi / rdx. A string operand that is not
/// fully numeric warns when it has a numeric prefix and throws the unsupported-operands
/// `TypeError` when it has none; every other operand returns untouched.
fn emit_str_check(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: mixed_numeric_str_check ---");
    emitter.label_global("__rt_mixed_numeric_str_check");
    if emitter.target.arch == Arch::X86_64 {
        emitter.instruction("push rbp");                                        // keep the stack 16-byte aligned for the nested calls
        emitter.instruction("mov rbp, rsp");                                    // establish a stable helper frame pointer
        emitter.instruction("sub rsp, 32");                                     // slots for the boxes and the operator code
        emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                    // keep the left box
        emitter.instruction("mov QWORD PTR [rbp - 16], rsi");                   // keep the right box
        emitter.instruction("mov QWORD PTR [rbp - 24], rdx");                   // keep the operator code
        emitter.instruction("call __rt_mixed_unbox");                           // rax=tag, rdi=string ptr, rdx=string length
        emitter.instruction("cmp rax, 1");                                      // only a string operand can be non-numeric
        emitter.instruction("jne __rt_mixed_numeric_str_check_other");          // numbers, bools and null never warn or throw
        emitter.instruction("mov rax, rdi");                                    // move the string pointer into the C-string ABI
        emitter.instruction("call __rt_cstr");                                  // copy the bounded string into numeric scratch storage
        emitter.instruction("mov rdi, rax");                                    // pass the scratch pointer to the numeric scanner
        emitter.instruction("call __rt_php_num_scan");                          // rax=clipped run, rdx=1 when the whole string was numeric
        emitter.instruction("test rdx, rdx");                                   // was the string fully numeric?
        emitter.instruction("jnz __rt_mixed_numeric_str_check_done");           // a fully numeric string never warns
        emitter.instruction("cmp BYTE PTR [rax], 0");                           // is there any numeric prefix?
        emitter.instruction("je __rt_mixed_numeric_str_check_throw");           // no prefix: php's TypeError
        emitter.instruction("call __rt_arith_scan_warn");                       // a leading-numeric string warns
        emitter.instruction("jmp __rt_mixed_numeric_str_check_done");           // and coerces its prefix
        emitter.label("__rt_mixed_numeric_str_check_other");
        emitter.instruction("cmp rax, 4");                                      // ints, floats and bools sit below the array tags
        emitter.instruction("jb __rt_mixed_numeric_str_check_done");            // php computes with them
        emitter.instruction("cmp rax, 8");                                      // null is the one other operand php converts
        emitter.instruction("je __rt_mixed_numeric_str_check_done");            // arrays, objects, closures and resources are refused
        emitter.label("__rt_mixed_numeric_str_check_throw");
        emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                    // the left box
        emitter.instruction("mov rdi, QWORD PTR [rbp - 16]");                   // the right box
        emitter.instruction("mov rsi, QWORD PTR [rbp - 24]");                   // the operator code
        emitter.instruction("call __rt_throw_unsupported_operands_by_code");    // throws, never returns
        emitter.label("__rt_mixed_numeric_str_check_done");
        emitter.instruction("leave");                                           // release the helper frame
        emitter.instruction("ret");                                             // return to the arithmetic helper
        return;
    }
    emitter.instruction("sub sp, sp, #48");                                     // allocate the helper frame
    emitter.instruction("stp x29, x30, [sp, #32]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #32");                                    // establish a stable helper frame pointer
    emitter.instruction("stp x1, x2, [sp]");                                    // keep the two boxes
    emitter.instruction("str x3, [sp, #16]");                                   // keep the operator code
    emitter.instruction("bl __rt_mixed_unbox");                                 // x0=tag, x1=string ptr, x2=string length
    emitter.instruction("cmp x0, #1");                                          // only a string operand can be non-numeric
    emitter.instruction("b.ne __rt_mixed_numeric_str_check_other");             // numbers, bools and null never warn or throw
    emitter.instruction("bl __rt_cstr");                                        // copy the bounded string into numeric scratch storage
    emitter.instruction("bl __rt_php_num_scan");                                // x0=clipped run, x1=1 when the whole string was numeric
    emitter.instruction("cbnz x1, __rt_mixed_numeric_str_check_done");          // a fully numeric string never warns
    emitter.instruction("ldrb w9, [x0]");                                       // first byte of the numeric run
    emitter.instruction("cbz w9, __rt_mixed_numeric_str_check_throw");          // no prefix: php's TypeError
    emitter.instruction("bl __rt_arith_scan_warn");                             // a leading-numeric string warns
    emitter.instruction("b __rt_mixed_numeric_str_check_done");                 // and coerces its prefix
    emitter.label("__rt_mixed_numeric_str_check_other");
    emitter.instruction("cmp x0, #4");                                          // ints, floats and bools sit below the array tags
    emitter.instruction("b.lo __rt_mixed_numeric_str_check_done");              // php computes with them
    emitter.instruction("cmp x0, #8");                                          // null is the one other operand php converts
    emitter.instruction("b.eq __rt_mixed_numeric_str_check_done");              // arrays, objects, closures and resources are refused
    emitter.label("__rt_mixed_numeric_str_check_throw");
    emitter.instruction("ldp x0, x1, [sp]");                                    // the two boxes
    emitter.instruction("ldr x2, [sp, #16]");                                   // the operator code
    emitter.instruction("bl __rt_throw_unsupported_operands_by_code");          // throws, never returns
    emitter.label("__rt_mixed_numeric_str_check_done");
    emitter.instruction("ldp x29, x30, [sp, #32]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #48");                                     // release the helper frame
    emitter.instruction("ret");                                                 // return to the arithmetic helper
}

/// Emits the inline gate in front of `__rt_mixed_numeric_str_check` for one operand: the call is
/// made only when the operand's box holds a string (tag 1) or a nested box (tag 7), so an int, a
/// float or a bool pays a few instructions and no call. `this`, `left` and `right` are memory
/// operands of the saved boxes in the helper's frame.
pub(super) fn emit_string_operand_check(
    emitter: &mut Emitter,
    id: &str,
    this: &str,
    left: &str,
    right: &str,
    code: i64,
) {
    emit_operand_gate(emitter, id, this, left, right, &|emitter: &mut Emitter| {
        if emitter.target.arch == Arch::X86_64 {
            emitter.instruction(&format!("mov rdx, {code}"));                   // the operator code
        } else {
            emitter.instruction(&format!("mov x3, #{code}"));                   // the operator code
        }
    });
}

/// The same gate for the bitwise helper, whose operator (0 `&`, 1 `|`, 2 `^`) is a runtime
/// selector in a frame slot; the operator code is `6 + selector`.
pub(super) fn emit_bitwise_operand_check(
    emitter: &mut Emitter,
    id: &str,
    this: &str,
    left: &str,
    right: &str,
    selector: &str,
) {
    emit_operand_gate(emitter, id, this, left, right, &|emitter: &mut Emitter| {
        if emitter.target.arch == Arch::X86_64 {
            emitter.instruction(&format!("mov rdx, {selector}"));               // the operator selector
            emitter.instruction("add rdx, 6");                                  // bitwise operator codes follow the arithmetic ones
        } else {
            emitter.instruction(&format!("ldr x3, {selector}"));                // the operator selector
            emitter.instruction("add x3, x3, #6");                              // bitwise operator codes follow the arithmetic ones
        }
    });
}

/// Shared body of the operand gates; `load_code` puts the operator code in the check's argument
/// register.
fn emit_operand_gate(
    emitter: &mut Emitter,
    id: &str,
    this: &str,
    left: &str,
    right: &str,
    load_code: &dyn Fn(&mut Emitter),
) {
    let skip = format!("__rt_numchk_skip_{id}");
    let slow = format!("__rt_numchk_slow_{id}");
    if emitter.target.arch == Arch::X86_64 {
        emitter.instruction(&format!("mov rax, {this}"));                       // the operand's box
        emitter.instruction("test rax, rax");                                   // a null box is not a string
        emitter.instruction(&format!("jz {skip}"));                             // nothing to report for null
        emitter.instruction("mov r11, QWORD PTR [rax]");                        // the box's payload tag
        emitter.instruction("cmp r11, 1");                                      // a string payload
        emitter.instruction(&format!("je {slow}"));                             // may be non-numeric
        emitter.instruction("cmp r11, 4");                                      // ints, floats and bools sit below the array tags
        emitter.instruction(&format!("jb {skip}"));                             // php computes with them
        emitter.instruction("cmp r11, 8");                                      // null converts; every other tag is refused or hides its own
        emitter.instruction(&format!("je {skip}"));                             // nothing to report for null
        emitter.label(&slow);
        emitter.instruction(&format!("mov rdi, {left}"));                       // the left box
        emitter.instruction(&format!("mov rsi, {right}"));                      // the right box
        load_code(emitter);
        emitter.instruction("call __rt_mixed_numeric_str_check");               // warn or throw for a non-numeric string
        emitter.label(&skip);
    } else {
        emitter.instruction(&format!("ldr x0, {this}"));                        // the operand's box
        emitter.instruction(&format!("cbz x0, {skip}"));                        // a null box is not a string
        emitter.instruction("ldr x9, [x0]");                                    // the box's payload tag
        emitter.instruction("cmp x9, #1");                                      // a string payload
        emitter.instruction(&format!("b.eq {slow}"));                           // may be non-numeric
        emitter.instruction("cmp x9, #4");                                      // ints, floats and bools sit below the array tags
        emitter.instruction(&format!("b.lo {skip}"));                           // php computes with them
        emitter.instruction("cmp x9, #8");                                      // null converts; every other tag is refused or hides its own
        emitter.instruction(&format!("b.eq {skip}"));                           // nothing to report for null
        emitter.label(&slow);
        emitter.instruction(&format!("ldr x1, {left}"));                        // the left box
        emitter.instruction(&format!("ldr x2, {right}"));                       // the right box
        load_code(emitter);
        emitter.instruction("bl __rt_mixed_numeric_str_check");                 // warn or throw for a non-numeric string
        emitter.label(&skip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// The operand pins a numeric helper hands to its TypeError thrower travel in registers and the
    /// thrower's own frame: no target may reference shared (process-global) state for them, because
    /// threaded `--web` workers would trample each other's pins.
    #[test]
    fn operand_pins_are_never_process_global_state() {
        for target in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(target).unwrap());
            emit_arith_operand_errors(&mut emitter);
            let asm = emitter.output();
            assert!(!asm.contains("_numeric_throw_pins"), "{target}: pins must not live in a global slot");
            assert!(asm.contains("__rt_throw_unsupported_operands_by_code_pinned"), "{target}: pinned entry");
        }
    }
}
