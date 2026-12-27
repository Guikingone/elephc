//! Purpose:
//! Emits `__rt_mixed_scalar_array_write`, the element write and append of a boxed cell that
//! holds no container: PHP refuses a number, `true` or a resource with an `Error`, and turns
//! `false` into an array with a deprecation.
//!
//! Called from:
//! - `__rt_mixed_array_set` and `__rt_mixed_array_append`, by a tail jump once the payload tag
//!   matches none of their containers.
//!
//! Key details:
//! - Same arguments as `__rt_mixed_array_set`; the owned boxed value is consumed on every path.
//! - The caller restores its frame first, so the return address is still the compiled call site,
//!   which is where the Error's line comes from.
//! - `false` is stored before the deprecation runs: PHP keeps the element when a user error
//!   handler throws, and nothing of this write may be pending while that handler runs.
//! - Payload tags that are neither scalar nor container keep releasing the value.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// PHP's message for an element write whose receiver is a number, `true` or a resource.
pub(crate) const SCALAR_ARRAY_WRITE_MESSAGE: &str = "Cannot use a scalar value as an array";
/// Complete deprecation line for an element write whose receiver is `false`.
pub(crate) const FALSE_TO_ARRAY_DEPRECATION: &str =
    "Deprecated: Automatic conversion of false to array is deprecated\n";

/// Emits `__rt_mixed_scalar_array_write` for the active target.
///
/// Inputs: the concrete cell, the key pair and the owned boxed value, in the first four integer
/// argument registers.
pub(crate) fn emit_mixed_scalar_array_write(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: mixed_scalar_array_write ---");
    emitter.label_global("__rt_mixed_scalar_array_write");
    if emitter.target.arch == Arch::X86_64 {
        emit_x86_64(emitter);
    } else {
        emit_aarch64(emitter);
    }
}

/// Emits the AArch64 body.
fn emit_aarch64(emitter: &mut Emitter) {
    emitter.instruction("sub sp, sp, #32");                                     // reserve the value slot and saved frame registers
    emitter.instruction("stp x29, x30, [sp, #16]");                             // preserve the caller frame and return address
    emitter.instruction("add x29, sp, #16");                                    // establish the helper frame pointer
    emitter.instruction("str x3, [sp, #0]");                                    // save the owned value consumed by every path
    emitter.instruction("ldr x9, [x0]");                                        // load the receiver's runtime payload tag
    emitter.instruction("cmp x9, #3");                                          // runtime tag 3 = bool
    emitter.instruction("b.eq __rt_mixed_scalar_array_write_bool");             // false converts, true is refused
    emitter.instruction("cbz x9, __rt_mixed_scalar_array_write_refuse");        // runtime tag 0 = int
    emitter.instruction("cmp x9, #2");                                          // runtime tag 2 = float
    emitter.instruction("b.eq __rt_mixed_scalar_array_write_refuse");           // a float is no container
    emitter.instruction("cmp x9, #9");                                          // runtime tag 9 = resource
    emitter.instruction("b.eq __rt_mixed_scalar_array_write_refuse");           // a resource is no container
    emitter.instruction("mov x0, x3");                                          // no PHP rule covers this payload: only retire the value
    emitter.instruction("bl __rt_decref_mixed");                                // release the value the write cannot store
    emitter.instruction("b __rt_mixed_scalar_array_write_done");                // return with the cell unchanged

    emitter.label("__rt_mixed_scalar_array_write_bool");
    emitter.instruction("ldr x9, [x0, #8]");                                    // load the bool payload
    emitter.instruction("cbnz x9, __rt_mixed_scalar_array_write_refuse");       // true is a scalar like any other
    // -- false becomes an array: a null cell already autovivifies in the shared setter --
    emitter.instruction("mov x9, #8");                                          // runtime tag 8 = null
    emitter.instruction("str x9, [x0]");                                        // retag the cell so the setter creates its array
    emitter.instruction("bl __rt_mixed_array_set");                             // store the element, consuming the value
    abi::emit_symbol_address(emitter, "x1", "_false_to_array_deprecation");
    abi::emit_load_int_immediate(emitter, "x2", FALSE_TO_ARRAY_DEPRECATION.len() as i64);
    emitter.instruction("bl __rt_diag_warning");                                // report the conversion through the active error handler
    emitter.label("__rt_mixed_scalar_array_write_done");
    emitter.instruction("ldp x29, x30, [sp, #16]");                             // restore the caller frame and return address
    emitter.instruction("add sp, sp, #32");                                     // release the helper frame
    emitter.instruction("ret");                                                 // return after the value was consumed

    emitter.label("__rt_mixed_scalar_array_write_refuse");
    emitter.instruction("ldr x0, [sp, #0]");                                    // reload the owned value
    emitter.instruction("bl __rt_decref_mixed");                                // release it before leaving through the Error
    abi::emit_symbol_address(emitter, "x1", "_scalar_array_write_message");
    abi::emit_load_int_immediate(emitter, "x2", SCALAR_ARRAY_WRITE_MESSAGE.len() as i64);
    emitter.instruction("ldp x29, x30, [sp, #16]");                             // restore the caller frame before unwinding
    emitter.instruction("add sp, sp, #32");                                     // release the helper frame
    emitter.instruction("b __rt_throw_error_message");                          // throw PHP's catchable Error
}

/// Emits the x86_64 body.
fn emit_x86_64(emitter: &mut Emitter) {
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish a stable helper frame
    emitter.instruction("sub rsp, 16");                                         // reserve the value slot while keeping call alignment
    emitter.instruction("mov QWORD PTR [rbp - 8], rcx");                        // save the owned value consumed by every path
    emitter.instruction("mov r10, QWORD PTR [rdi]");                            // load the receiver's runtime payload tag
    emitter.instruction("cmp r10, 3");                                          // runtime tag 3 = bool
    emitter.instruction("je __rt_mixed_scalar_array_write_bool");               // false converts, true is refused
    emitter.instruction("test r10, r10");                                       // runtime tag 0 = int
    emitter.instruction("je __rt_mixed_scalar_array_write_refuse");             // an int is no container
    emitter.instruction("cmp r10, 2");                                          // runtime tag 2 = float
    emitter.instruction("je __rt_mixed_scalar_array_write_refuse");             // a float is no container
    emitter.instruction("cmp r10, 9");                                          // runtime tag 9 = resource
    emitter.instruction("je __rt_mixed_scalar_array_write_refuse");             // a resource is no container
    emitter.instruction("mov rax, rcx");                                        // no PHP rule covers this payload: only retire the value
    emitter.instruction("call __rt_decref_mixed");                              // release the value the write cannot store
    emitter.instruction("jmp __rt_mixed_scalar_array_write_done");              // return with the cell unchanged

    emitter.label("__rt_mixed_scalar_array_write_bool");
    emitter.instruction("cmp QWORD PTR [rdi + 8], 0");                          // is the bool payload false?
    emitter.instruction("jne __rt_mixed_scalar_array_write_refuse");            // true is a scalar like any other
    // -- false becomes an array: a null cell already autovivifies in the shared setter --
    emitter.instruction("mov QWORD PTR [rdi], 8");                              // retag the cell as null so the setter creates its array
    emitter.instruction("call __rt_mixed_array_set");                           // store the element, consuming the value
    abi::emit_symbol_address(emitter, "rdi", "_false_to_array_deprecation");
    abi::emit_load_int_immediate(emitter, "rsi", FALSE_TO_ARRAY_DEPRECATION.len() as i64);
    emitter.instruction("call __rt_diag_warning");                              // report the conversion through the active error handler
    emitter.label("__rt_mixed_scalar_array_write_done");
    emitter.instruction("mov rsp, rbp");                                        // release the helper frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return after the value was consumed

    emitter.label("__rt_mixed_scalar_array_write_refuse");
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // reload the owned value
    emitter.instruction("call __rt_decref_mixed");                              // release it before leaving through the Error
    abi::emit_symbol_address(emitter, "rax", "_scalar_array_write_message");
    abi::emit_load_int_immediate(emitter, "rdx", SCALAR_ARRAY_WRITE_MESSAGE.len() as i64);
    emitter.instruction("mov rsp, rbp");                                        // release the helper frame before unwinding
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("jmp __rt_throw_error_message");                        // throw PHP's catchable Error
}
