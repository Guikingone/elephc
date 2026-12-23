//! Purpose:
//! Emits `__rt_obj_str_loose_eq` and `__rt_obj_str_compare`, PHP's `==` and `<=>` between an
//! object and a string: a class with `__toString` converts and compares as strings, any other
//! object is unequal, or ranks above the string.
//!
//! Called from:
//! - `__rt_mixed_loose_eq_d` and `__rt_php_compare`, through
//!   `crate::codegen_support::runtime::compare`.
//!
//! Key details:
//! - `__toString` runs user code, which may throw or overwrite the variables holding the
//!   operands: both boxed cells are retained and published as exception-owned for the call.
//! - The class is judged by the same `_class_tostring_ptrs` table `__rt_mixed_cast_string`
//!   dispatches through, before anything is retained.

use crate::codegen_support::{abi, emit::Emitter, platform::Arch};

/// What tells the two helpers apart.
struct Variant {
    name: &'static str,
    /// Label prefix of the helper's two exits.
    prefix: &'static str,
    /// The string helper applied to the converted text and the string operand.
    compare: &'static str,
    /// `<=>` takes over the caller's references to both cells; `==` only borrows them.
    consumes: bool,
}

/// Emits `__rt_obj_str_loose_eq` and `__rt_obj_str_compare` for the active target.
///
/// AArch64 `x0` = boxed object cell, `x1` = boxed string cell, result in `x0`; x86_64 `rdi`,
/// `rsi`, result in `rax`. `__rt_obj_str_loose_eq` answers a boolean and borrows both cells.
/// `__rt_obj_str_compare` answers -1, 0 or 1 with the object on the left, or 2 when its class has
/// no `__toString`, and releases one reference of each cell on every path, a throw included.
pub fn emit_obj_str_loose_eq(emitter: &mut Emitter) {
    for variant in [
        Variant { name: "__rt_obj_str_loose_eq", prefix: "__rt_osle", compare: "__rt_str_loose_eq", consumes: false },
        Variant { name: "__rt_obj_str_compare", prefix: "__rt_oscmp", compare: "__rt_str_smart_cmp", consumes: true },
    ] {
        if emitter.target.arch == Arch::X86_64 {
            emit_x86_64(emitter, &variant);
        } else {
            emit_aarch64(emitter, &variant);
        }
    }
}

/// Emits the AArch64 helper.
///
/// Frame (128 bytes): `[sp,#0]` object cell, `[sp,#8]` string cell, `[sp,#16]`/`[sp,#24]` the
/// converted text, `[sp,#32]` result, `[sp,#48]` saved `x29`/`x30`, then two 32-byte owner guards.
fn emit_aarch64(emitter: &mut Emitter, variant: &Variant) {
    let false_label = format!("{}_false", variant.prefix);
    let done_label = format!("{}_done", variant.prefix);
    emitter.blank();
    emitter.comment(&format!("--- runtime: {} ---", &variant.name[5..]));
    emitter.label_global(variant.name);
    emitter.instruction("sub sp, sp, #128");                                    // allocate the comparison frame
    emitter.instruction("stp x29, x30, [sp, #48]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #48");                                    // establish the comparison frame pointer
    emitter.instruction("stp x0, x1, [sp, #0]");                                // save both boxed operands
    // -- only a class that publishes __toString can equal a string --
    emitter.instruction("bl __rt_mixed_unbox");                                 // expose the object pointer in x1
    emitter.instruction("ldr x11, [x1]");                                       // load the dense runtime class id
    emitter.instruction(&format!("tbnz x11, #63, {false_label}"));              // synthetic negative ids index no native metadata
    abi::emit_load_symbol_to_reg(emitter, "x10", "_class_tostring_count", 0);
    emitter.instruction("cmp x11, x10");                                        // is the class id inside the generated table?
    emitter.instruction(&format!("b.hs {false_label}"));                        // out-of-range ids have no native conversion
    abi::emit_symbol_address(emitter, "x10", "_class_tostring_ptrs");
    emitter.instruction("ldr x10, [x10, x11, lsl #3]");                         // resolve the concrete or inherited __toString
    emitter.instruction(&format!("cbz x10, {false_label}"));                    // an object without __toString never equals a string
    // -- keep both operands alive while user code runs --
    if !variant.consumes {
        emitter.instruction("ldr x0, [sp, #0]");                                // reload the object cell
        emitter.instruction("bl __rt_incref");                                  // retain it across __toString
    }
    emitter.instruction("ldr x0, [sp, #0]");                                    // reload the retained object cell
    abi::emit_guard_owned_at_stack(emitter, "x0", "__rt_exception_release_owned", 64);
    if !variant.consumes {
        emitter.instruction("ldr x0, [sp, #8]");                                // reload the string cell
        emitter.instruction("bl __rt_incref");                                  // retain it across __toString
    }
    emitter.instruction("ldr x0, [sp, #8]");                                    // reload the retained string cell
    abi::emit_guard_owned_at_stack(emitter, "x0", "__rt_exception_release_owned", 96);
    emitter.instruction("ldr x0, [sp, #0]");                                    // pass the boxed object to the string cast
    emitter.instruction("bl __rt_mixed_cast_string");                           // call __toString and own its text in x1/x2
    emitter.instruction("stp x1, x2, [sp, #16]");                               // save the converted text
    emitter.instruction("ldr x0, [sp, #8]");                                    // reload the string cell
    emitter.instruction("bl __rt_mixed_unbox");                                 // string -> x1=pointer, x2=length
    emitter.instruction("mov x3, x1");                                          // pass the original string as the right operand
    emitter.instruction("mov x4, x2");                                          // pass the original length
    emitter.instruction("ldp x1, x2, [sp, #16]");                               // pass the converted text as the left operand
    abi::emit_call_label(emitter, variant.compare);                             // apply PHP's string rule
    if variant.consumes {
        emitter.instruction("cmp x0, #0");                                      // read the sign of the three-way result
        emitter.instruction("cset x0, gt");                                     // 1 when the converted text sorts after
        emitter.instruction("csinv x0, x0, xzr, ge");                           // -1 when it sorts first
    }
    emitter.instruction("str x0, [sp, #32]");                                   // save the comparison result
    emitter.instruction("ldr x0, [sp, #16]");                                   // reload the converted text
    emitter.instruction("bl __rt_heap_free_safe");                              // release it
    abi::emit_unguard_owned_at_stack(emitter, 64);
    emitter.instruction("ldr x0, [sp, #0]");                                    // reload the retained object cell
    emitter.instruction("bl __rt_decref_mixed");                                // drop the reference taken above
    abi::emit_unguard_owned_at_stack(emitter, 96);
    emitter.instruction("ldr x0, [sp, #8]");                                    // reload the retained string cell
    emitter.instruction("bl __rt_decref_mixed");                                // drop the reference taken above
    emitter.instruction("ldr x0, [sp, #32]");                                   // return the comparison result
    emitter.instruction(&format!("b {done_label}"));                            // skip the not-stringable exit
    emitter.label(&false_label);
    if variant.consumes {
        emitter.instruction("ldr x0, [sp, #0]");                                // reload the object cell this helper took over
        emitter.instruction("bl __rt_decref_mixed");                            // release it
        emitter.instruction("ldr x0, [sp, #8]");                                // reload the string cell this helper took over
        emitter.instruction("bl __rt_decref_mixed");                            // release it
        emitter.instruction("mov x0, #2");                                      // report a class without __toString
    } else {
        emitter.instruction("mov x0, #0");                                      // report inequality
    }
    emitter.label(&done_label);
    emitter.instruction("ldp x29, x30, [sp, #48]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #128");                                    // release the comparison frame
    emitter.instruction("ret");                                                 // return the boolean
}

/// Emits the x86_64 helper.
///
/// Frame (112 bytes below `rbp`): `[rbp-8]` object cell, `[rbp-16]` string cell,
/// `[rbp-24]`/`[rbp-32]` the converted text, `[rbp-40]` result; the bottom 64 bytes hold two
/// owner guards.
fn emit_x86_64(emitter: &mut Emitter, variant: &Variant) {
    let false_label = format!("{}_false", variant.prefix);
    let done_label = format!("{}_done", variant.prefix);
    emitter.blank();
    emitter.comment(&format!("--- runtime: {} ---", &variant.name[5..]));
    emitter.label_global(variant.name);
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the comparison frame
    emitter.instruction("sub rsp, 112");                                        // reserve aligned locals and both guards
    emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                        // save the object cell
    emitter.instruction("mov QWORD PTR [rbp - 16], rsi");                       // save the string cell
    // -- only a class that publishes __toString can equal a string --
    emitter.instruction("mov rax, rdi");                                        // pass the object cell to the unbox helper
    emitter.instruction("call __rt_mixed_unbox");                               // expose the object pointer in rdi
    emitter.instruction("mov r11, QWORD PTR [rdi]");                            // load the dense runtime class id
    emitter.instruction("test r11, r11");                                       // synthetic negative ids index no native metadata
    emitter.instruction(&format!("js {false_label}"));                          // such an object never equals a string
    abi::emit_load_symbol_to_reg(emitter, "r10", "_class_tostring_count", 0);
    emitter.instruction("cmp r11, r10");                                        // is the class id inside the generated table?
    emitter.instruction(&format!("jae {false_label}"));                         // out-of-range ids have no native conversion
    abi::emit_symbol_address(emitter, "r10", "_class_tostring_ptrs");
    emitter.instruction("cmp QWORD PTR [r10 + r11 * 8], 0");                    // does the class publish __toString?
    emitter.instruction(&format!("je {false_label}"));                          // an object without it never equals a string
    // -- keep both operands alive while user code runs --
    if !variant.consumes {
        emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                    // reload the object cell
        emitter.instruction("call __rt_incref");                                // retain it across __toString
    }
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // reload the retained object cell
    abi::emit_guard_owned_at_stack(emitter, "rax", "__rt_exception_release_owned", 0);
    if !variant.consumes {
        emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                   // reload the string cell
        emitter.instruction("call __rt_incref");                                // retain it across __toString
    }
    emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                       // reload the retained string cell
    abi::emit_guard_owned_at_stack(emitter, "rax", "__rt_exception_release_owned", 32);
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // pass the boxed object to the string cast
    emitter.instruction("call __rt_mixed_cast_string");                         // call __toString and own its text in rax/rdx
    emitter.instruction("mov QWORD PTR [rbp - 24], rax");                       // save the converted pointer
    emitter.instruction("mov QWORD PTR [rbp - 32], rdx");                       // save the converted length
    emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                       // reload the string cell
    emitter.instruction("call __rt_mixed_unbox");                               // string -> rdi=pointer, rdx=length
    emitter.instruction("mov rcx, rdx");                                        // pass the original length
    emitter.instruction("mov rdx, rdi");                                        // pass the original string as the right operand
    emitter.instruction("mov rdi, QWORD PTR [rbp - 24]");                       // pass the converted pointer as the left operand
    emitter.instruction("mov rsi, QWORD PTR [rbp - 32]");                       // pass the converted length
    abi::emit_call_label(emitter, variant.compare);                             // apply PHP's string rule
    if variant.consumes {
        emitter.instruction("xor ecx, ecx");                                    // start the normalized result at zero
        emitter.instruction("test rax, rax");                                   // read the sign of the three-way result
        emitter.instruction("setg cl");                                         // 1 when the converted text sorts after
        emitter.instruction("mov rdx, -1");                                     // the result when it sorts first
        emitter.instruction("cmovl rcx, rdx");                                  // select it
        emitter.instruction("mov rax, rcx");                                    // publish -1, 0 or 1
    }
    emitter.instruction("mov QWORD PTR [rbp - 40], rax");                       // save the comparison result
    emitter.instruction("mov rax, QWORD PTR [rbp - 24]");                       // reload the converted text
    emitter.instruction("call __rt_heap_free_safe");                            // release it
    abi::emit_unguard_owned_at_stack(emitter, 0);
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // reload the retained object cell
    emitter.instruction("call __rt_decref_mixed");                              // drop the reference taken above
    abi::emit_unguard_owned_at_stack(emitter, 32);
    emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                       // reload the retained string cell
    emitter.instruction("call __rt_decref_mixed");                              // drop the reference taken above
    emitter.instruction("mov rax, QWORD PTR [rbp - 40]");                       // return the comparison result
    emitter.instruction(&format!("jmp {done_label}"));                          // skip the not-stringable exit
    emitter.label(&false_label);
    if variant.consumes {
        emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                    // reload the object cell this helper took over
        emitter.instruction("call __rt_decref_mixed");                          // release it
        emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                   // reload the string cell this helper took over
        emitter.instruction("call __rt_decref_mixed");                          // release it
        emitter.instruction("mov eax, 2");                                      // report a class without __toString
    } else {
        emitter.instruction("xor eax, eax");                                    // report inequality
    }
    emitter.label(&done_label);
    emitter.instruction("add rsp, 112");                                        // release the comparison frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return the boolean
}
