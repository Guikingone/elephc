//! Purpose:
//! Emits `__rt_callable_loose_eq`, PHP's `==` between two Closure descriptors that are not the
//! same object: equal when both are bound methods or named functions (`$o->m(...)`,
//! `f(...)`, `Closure::fromCallable()`) of the same function with the same bound receiver.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via the compare module.
//! - `__rt_mixed_loose_eq` once both operands unbox to the callable tag.
//!
//! Key details:
//! - php's closure comparison (`zend_closure_compare`) is true only for two "fake" closures with
//!   the same function, `$this` and called scope. A closure written with `function () {}` or
//!   `fn () =>` is a real one and equals only itself, which the caller's identity test already
//!   answered.
//! - The function is identified by the descriptor's PHP name (`"Class::method"`, `"fn"`), read
//!   byte for byte, because the same method reaches a descriptor through several templates.
//! - A descriptor with a non-zero environment word owns a receiver capture at the runtime capture
//!   offset; the two receivers must be the same object.

use crate::codegen_support::callable_descriptor::{
    CALLABLE_DESC_ENVIRONMENT_OFFSET, CALLABLE_DESC_KIND_CALLBACK_ADAPTER,
    CALLABLE_DESC_KIND_CLOSURE, CALLABLE_DESC_KIND_MASK, CALLABLE_DESC_NAME_LEN_OFFSET,
    CALLABLE_DESC_NAME_OFFSET, CALLABLE_DESC_RUNTIME_CAPTURE_OFFSET,
};
use crate::codegen_support::{emit::Emitter, platform::Arch};

/// Emits `__rt_callable_loose_eq` for the active target.
///
/// Input: AArch64 `x0`/`x1` (x86_64 `rdi`/`rsi`) = the two distinct descriptor pointers.
/// Output: `x0` / `rax` = 1 when php would call the two Closures equal. Leaf routine: clobbers
/// only caller-saved scratch registers.
pub fn emit_callable_loose_eq(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: callable_loose_eq ---");
    emitter.label_global("__rt_callable_loose_eq");
    match emitter.target.arch {
        Arch::AArch64 => emit_aarch64(emitter),
        Arch::X86_64 => emit_x86_64(emitter),
    }
}

/// Emits the AArch64 body: kind guard, name compare, receiver compare.
fn emit_aarch64(emitter: &mut Emitter) {
    let name = CALLABLE_DESC_NAME_OFFSET;
    let len = CALLABLE_DESC_NAME_LEN_OFFSET;
    let env = CALLABLE_DESC_ENVIRONMENT_OFFSET;
    let capture = CALLABLE_DESC_RUNTIME_CAPTURE_OFFSET;
    for (reg, desc) in [("x9", "x0"), ("x10", "x1")] {
        emitter.instruction(&format!("ldr {reg}, [{desc}]"));                   // load the descriptor kind word
        emitter.instruction(&format!("and {reg}, {reg}, #{CALLABLE_DESC_KIND_MASK}")); // keep the kind, drop the origin flags
        emitter.instruction(&format!("cmp {reg}, #{CALLABLE_DESC_KIND_CLOSURE}")); // is it a closure written in the source?
        emitter.instruction("b.eq __rt_cle_false");                             // a real closure equals only itself
        emitter.instruction(&format!("cmp {reg}, #{CALLABLE_DESC_KIND_CALLBACK_ADAPTER}")); // is it an internal callback adapter?
        emitter.instruction("b.eq __rt_cle_false");                             // adapters have no function identity
    }
    emitter.instruction(&format!("ldr x2, [x0, #{name}]"));                     // left function name pointer
    emitter.instruction(&format!("ldr x3, [x1, #{name}]"));                     // right function name pointer
    emitter.instruction("cbz x2, __rt_cle_false");                              // an unnamed descriptor has no function identity
    emitter.instruction("cbz x3, __rt_cle_false");                              // an unnamed descriptor has no function identity
    emitter.instruction(&format!("ldr x4, [x0, #{len}]"));                      // left function name length
    emitter.instruction(&format!("ldr x5, [x1, #{len}]"));                      // right function name length
    emitter.instruction("cmp x4, x5");                                          // do the names have the same length?
    emitter.instruction("b.ne __rt_cle_false");                                 // different lengths name different functions
    emitter.label("__rt_cle_name_loop");
    emitter.instruction("cbz x4, __rt_cle_names_equal");                        // every byte matched
    emitter.instruction("ldrb w6, [x2], #1");                                   // next left name byte
    emitter.instruction("ldrb w7, [x3], #1");                                   // next right name byte
    emitter.instruction("cmp w6, w7");                                          // do the bytes match?
    emitter.instruction("b.ne __rt_cle_false");                                 // different function names
    emitter.instruction("sub x4, x4, #1");                                      // one byte fewer to compare
    emitter.instruction("b __rt_cle_name_loop");                                // keep comparing the names
    emitter.label("__rt_cle_names_equal");
    emitter.instruction(&format!("ldr x6, [x0, #{env}]"));                      // left environment record (0 without a bound receiver)
    emitter.instruction(&format!("ldr x7, [x1, #{env}]"));                      // right environment record
    emitter.instruction("cbz x6, __rt_cle_left_unbound");                       // the left Closure binds no receiver
    emitter.instruction("cbz x7, __rt_cle_false");                              // only the left Closure binds one
    emitter.instruction(&format!("ldr x6, [x0, #{capture}]"));                  // left bound receiver
    emitter.instruction(&format!("ldr x7, [x1, #{capture}]"));                  // right bound receiver
    emitter.instruction("cmp x6, x7");                                          // is it the same bound object?
    emitter.instruction("cset x0, eq");                                         // equal only for the same receiver
    emitter.instruction("ret");                                                 // return the comparison result
    emitter.label("__rt_cle_left_unbound");
    emitter.instruction("cmp x7, #0");                                          // does the right Closure bind a receiver?
    emitter.instruction("cset x0, eq");                                         // equal only when neither binds one
    emitter.instruction("ret");                                                 // return the comparison result
    emitter.label("__rt_cle_false");
    emitter.instruction("mov x0, #0");                                          // the two Closures differ
    emitter.instruction("ret");                                                 // return false
}

/// Emits the x86_64 body: kind guard, name compare, receiver compare.
fn emit_x86_64(emitter: &mut Emitter) {
    let name = CALLABLE_DESC_NAME_OFFSET;
    let len = CALLABLE_DESC_NAME_LEN_OFFSET;
    let env = CALLABLE_DESC_ENVIRONMENT_OFFSET;
    let capture = CALLABLE_DESC_RUNTIME_CAPTURE_OFFSET;
    for desc in ["rdi", "rsi"] {
        emitter.instruction(&format!("mov rax, QWORD PTR [{desc}]"));           // load the descriptor kind word
        emitter.instruction(&format!("and rax, {CALLABLE_DESC_KIND_MASK}"));    // keep the kind, drop the origin flags
        emitter.instruction(&format!("cmp rax, {CALLABLE_DESC_KIND_CLOSURE}")); // is it a closure written in the source?
        emitter.instruction("je __rt_cle_false");                               // a real closure equals only itself
        emitter.instruction(&format!("cmp rax, {CALLABLE_DESC_KIND_CALLBACK_ADAPTER}")); // is it an internal callback adapter?
        emitter.instruction("je __rt_cle_false");                               // adapters have no function identity
    }
    emitter.instruction(&format!("mov rdx, QWORD PTR [rdi + {name}]"));         // left function name pointer
    emitter.instruction(&format!("mov rcx, QWORD PTR [rsi + {name}]"));         // right function name pointer
    emitter.instruction("test rdx, rdx");                                       // does the left descriptor carry a name?
    emitter.instruction("jz __rt_cle_false");                                   // an unnamed descriptor has no function identity
    emitter.instruction("test rcx, rcx");                                       // does the right descriptor carry a name?
    emitter.instruction("jz __rt_cle_false");                                   // an unnamed descriptor has no function identity
    emitter.instruction(&format!("mov r8, QWORD PTR [rdi + {len}]"));           // left function name length
    emitter.instruction(&format!("cmp r8, QWORD PTR [rsi + {len}]"));           // do the names have the same length?
    emitter.instruction("jne __rt_cle_false");                                  // different lengths name different functions
    emitter.label("__rt_cle_name_loop");
    emitter.instruction("test r8, r8");                                         // any bytes left to compare?
    emitter.instruction("jz __rt_cle_names_equal");                             // every byte matched
    emitter.instruction("movzx r9d, BYTE PTR [rdx]");                           // next left name byte
    emitter.instruction("cmp r9b, BYTE PTR [rcx]");                             // does it match the right name byte?
    emitter.instruction("jne __rt_cle_false");                                  // different function names
    emitter.instruction("add rdx, 1");                                          // advance the left name
    emitter.instruction("add rcx, 1");                                          // advance the right name
    emitter.instruction("sub r8, 1");                                           // one byte fewer to compare
    emitter.instruction("jmp __rt_cle_name_loop");                              // keep comparing the names
    emitter.label("__rt_cle_names_equal");
    emitter.instruction(&format!("mov rdx, QWORD PTR [rdi + {env}]"));          // left environment record (0 without a bound receiver)
    emitter.instruction(&format!("mov rcx, QWORD PTR [rsi + {env}]"));          // right environment record
    emitter.instruction("test rdx, rdx");                                       // does the left Closure bind a receiver?
    emitter.instruction("jz __rt_cle_left_unbound");                            // the left Closure binds none
    emitter.instruction("test rcx, rcx");                                       // does the right Closure bind a receiver?
    emitter.instruction("jz __rt_cle_false");                                   // only the left Closure binds one
    emitter.instruction(&format!("mov rdx, QWORD PTR [rdi + {capture}]"));      // left bound receiver
    emitter.instruction(&format!("cmp rdx, QWORD PTR [rsi + {capture}]"));      // is it the same bound object?
    emitter.instruction("sete al");                                             // equal only for the same receiver
    emitter.instruction("movzx eax, al");                                       // widen the result to the integer register
    emitter.instruction("ret");                                                 // return the comparison result
    emitter.label("__rt_cle_left_unbound");
    emitter.instruction("test rcx, rcx");                                       // does the right Closure bind a receiver?
    emitter.instruction("sete al");                                             // equal only when neither binds one
    emitter.instruction("movzx eax, al");                                       // widen the result to the integer register
    emitter.instruction("ret");                                                 // return the comparison result
    emitter.label("__rt_cle_false");
    emitter.instruction("xor eax, eax");                                        // the two Closures differ
    emitter.instruction("ret");                                                 // return false
}
