//! Purpose:
//! Emits `__rt_diag_escape_html`, which escapes the text of a diagnostic raised by an internal
//! function when `html_errors` is on, as php-src's `php_verror()` does.
//!
//! Called from:
//! - `warning_dispatch::emit_warning_dispatch()`, once per completed diagnostic, before the user
//!   error handler, `error_get_last()`, the log and the display read it.
//!
//! Key details:
//! - Only `function(arguments): text` is escaped. The engine's own diagnostics (`Undefined array
//!   key "x"`) and `trigger_error()` keep their bytes, in php too.
//! - `&`, `"`, `<` and `>` are escaped and `'` is not (`ENT_COMPAT`).
//! - The message is a libc allocation the dispatcher owns; an escaped one replaces it. Entities
//!   are written eight bytes at a time, so the new buffer keeps eight spare bytes.

use crate::codegen_support::{abi, emit::Emitter, platform::Arch};

/// The escaped bytes, their entities and what an entity adds to the length.
const ENTITIES: [(u8, &[u8]); 4] = [(b'&', b"&amp;"), (b'"', b"&quot;"), (b'<', b"&lt;"), (b'>', b"&gt;")];

/// Selects one instruction of the shared routine for the target.
fn ins(e: &mut Emitter, arm: &str, x86: &str) {
    e.instruction(if e.target.arch == Arch::AArch64 { arm } else { x86 });      // emit the matching instruction of this shared step
}

/// Branches to `label` when the comparison just made found equal operands.
fn branch_equal(e: &mut Emitter, label: &str) {
    ins(e, &format!("b.eq {label}"), &format!("je {label}"));
}

/// Loads the message byte at the walk index plus `ahead` into the byte register.
fn load_byte(e: &mut Emitter, ahead: usize) {
    if e.target.arch == Arch::AArch64 {
        e.instruction(&format!("add x10, x21, #{ahead}"));                      // the position to read
        e.instruction("ldrb w9, [x19, x10]");                                   // the message byte there
    } else {
        e.instruction(&format!("movzx eax, BYTE PTR [rbx + r13 + {ahead}]"));   // the message byte at the position to read
    }
}

/// Compares the loaded message byte with one character.
fn compare_byte(e: &mut Emitter, byte: u8) {
    ins(e, &format!("cmp w9, #{byte}"), &format!("cmp eax, {byte}"));
}

/// Emits `__rt_diag_escape_html`.
///
/// Input: the message pointer, its length and the length of its level prefix, in the first three
/// integer argument registers. Output: the pointer and length to use from now on, in `x0`/`x1` or
/// `rax`/`rdx`. An allocation failure keeps the unescaped message out of the page by answering an
/// empty one.
pub(super) fn emit_diag_escape_html(e: &mut Emitter) {
    let arm = e.target.arch == Arch::AArch64;
    e.blank();
    e.comment("--- runtime: diag_escape_html ---");
    e.label_global("__rt_diag_escape_html");
    if arm {
        e.instruction("stp x29, x30, [sp, #-64]!");                             // open the frame
        e.instruction("mov x29, sp");                                           // establish the frame pointer
        e.instruction("stp x19, x20, [sp, #16]");                               // preserve the message pointer and length registers
        e.instruction("stp x21, x22, [sp, #32]");                               // preserve the index and growth registers
        e.instruction("stp x23, x24, [sp, #48]");                               // preserve the destination and prefix registers
        e.instruction("mov x19, x0");                                           // the message
        e.instruction("mov x20, x1");                                           // its length
        e.instruction("mov x24, x2");                                           // where its text starts
        e.instruction("mov x21, x2");                                           // walk from the text
        e.instruction("mov x22, #0");                                           // no growth counted yet
    } else {
        e.instruction("push rbp");                                              // open the frame
        e.instruction("mov rbp, rsp");                                          // establish the frame pointer
        for register in ["rbx", "r12", "r13", "r14", "r15"] {
            e.instruction(&format!("push {register}"));                         // preserve a callee-saved walk register
        }
        e.instruction("push rdx");                                              // where the text starts, keeping the stack aligned
        e.instruction("mov rbx, rdi");                                          // the message
        e.instruction("mov r12, rsi");                                          // its length
        e.instruction("mov r13, rdx");                                          // walk from the text
        e.instruction("xor r14d, r14d");                                        // no growth counted yet
    }
    let html = if arm { "x9" } else { "rax" };
    abi::emit_load_symbol_to_reg(e, html, "_rt_html_errors", 0);
    if arm {
        e.instruction("cbz x9, __rt_diag_escape_html_done");                    // a plain-text diagnostic keeps its bytes
    } else {
        e.instruction("test rax, rax");                                         // is html_errors on?
        e.instruction("jz __rt_diag_escape_html_done");                         // a plain-text diagnostic keeps its bytes
    }

    // -- the text must open with a function name, then a parenthesis --
    e.label("__rt_diag_escape_html_name");
    ins(e, "cmp x21, x20", "cmp r13, r12");
    ins(e, "b.hs __rt_diag_escape_html_done", "jae __rt_diag_escape_html_done");
    load_byte(e, 0);
    ins(e, "add x21, x21, #1", "inc r13");
    compare_byte(e, b'(');
    branch_equal(e, "__rt_diag_escape_html_arguments");
    for byte in [b'_', b'\\'] {
        compare_byte(e, byte);
        branch_equal(e, "__rt_diag_escape_html_name");
    }
    compare_byte(e, 128);
    ins(e, "b.hs __rt_diag_escape_html_name", "jae __rt_diag_escape_html_name");
    // Digits and `:`, which follows them.
    ins(e, "sub w10, w9, #48", "lea ecx, [rax - 48]");
    ins(e, "cmp w10, #11", "cmp ecx, 11");
    ins(e, "b.lo __rt_diag_escape_html_name", "jb __rt_diag_escape_html_name");
    ins(e, "orr w10, w9, #32", "or eax, 32");
    ins(e, "sub w10, w10, #97", "sub eax, 97");
    ins(e, "cmp w10, #26", "cmp eax, 26");
    ins(e, "b.lo __rt_diag_escape_html_name", "jb __rt_diag_escape_html_name");
    abi::emit_jump(e, "__rt_diag_escape_html_done");

    // -- and the parenthesis must close before `: ` --
    e.label("__rt_diag_escape_html_arguments");
    ins(e, "add x10, x21, #2", "lea rcx, [r13 + 2]");
    ins(e, "cmp x10, x20", "cmp rcx, r12");
    ins(e, "b.hs __rt_diag_escape_html_done", "jae __rt_diag_escape_html_done");
    for (ahead, byte) in [(0, b')'), (1, b':'), (2, b' ')] {
        load_byte(e, ahead);
        compare_byte(e, byte);
        ins(e, "b.ne __rt_diag_escape_html_next", "jne __rt_diag_escape_html_next");
    }
    abi::emit_jump(e, "__rt_diag_escape_html_measure");
    e.label("__rt_diag_escape_html_next");
    ins(e, "add x21, x21, #1", "inc r13");
    abi::emit_jump(e, "__rt_diag_escape_html_arguments");

    // -- count what the entities add --
    e.label("__rt_diag_escape_html_measure");
    ins(e, "mov x21, x24", "mov r13, QWORD PTR [rsp]");
    e.label("__rt_diag_escape_html_count");
    ins(e, "cmp x21, x20", "cmp r13, r12");
    ins(e, "b.hs __rt_diag_escape_html_counted", "jae __rt_diag_escape_html_counted");
    load_byte(e, 0);
    ins(e, "add x21, x21, #1", "inc r13");
    for (byte, entity) in ENTITIES {
        let other = format!("__rt_diag_escape_html_count_not_{byte}");
        compare_byte(e, byte);
        ins(e, &format!("b.ne {other}"), &format!("jne {other}"));
        let growth = entity.len() - 1;
        ins(e, &format!("add x22, x22, #{growth}"), &format!("add r14, {growth}"));
        e.label(&other);
    }
    abi::emit_jump(e, "__rt_diag_escape_html_count");
    e.label("__rt_diag_escape_html_counted");
    if arm {
        e.instruction("cbz x22, __rt_diag_escape_html_done");                   // nothing to escape
        e.instruction("add x0, x20, x22");                                      // the escaped length
        e.instruction("add x0, x0, #8");                                        // room for the last eight-byte store
    } else {
        e.instruction("test r14, r14");                                         // does any byte need an entity?
        e.instruction("jz __rt_diag_escape_html_done");                         // nothing to escape
        e.instruction("lea rdi, [r12 + r14 + 8]");                              // the escaped length and room for the last eight-byte store
    }
    abi::emit_call_label(e, &e.target.extern_symbol("malloc"));
    ins(e, "mov x23, x0", "mov r15, rax");
    abi::emit_branch_if_int_result_zero(e, "__rt_diag_escape_html_failed");

    // -- copy the message, prefix included, with its entities --
    if arm {
        e.instruction("mov x21, #0");                                           // read from the first byte
        e.instruction("mov x11, x23");                                          // write from the new buffer's first byte
    } else {
        e.instruction("xor r13d, r13d");                                        // read from the first byte
        e.instruction("mov rcx, r15");                                          // write from the new buffer's first byte
    }
    e.label("__rt_diag_escape_html_copy");
    ins(e, "cmp x21, x20", "cmp r13, r12");
    ins(e, "b.hs __rt_diag_escape_html_copied", "jae __rt_diag_escape_html_copied");
    load_byte(e, 0);
    ins(e, "add x21, x21, #1", "inc r13");
    for (byte, entity) in ENTITIES {
        let other = format!("__rt_diag_escape_html_copy_not_{byte}");
        compare_byte(e, byte);
        ins(e, &format!("b.ne {other}"), &format!("jne {other}"));
        let mut word = [0u8; 8];
        word[..entity.len()].copy_from_slice(entity);
        abi::emit_load_int_immediate(e, if arm { "x12" } else { "rdx" }, i64::from_le_bytes(word));
        ins(e, "str x12, [x11]", "mov QWORD PTR [rcx], rdx");
        ins(e, &format!("add x11, x11, #{}", entity.len()), &format!("add rcx, {}", entity.len()));
        abi::emit_jump(e, "__rt_diag_escape_html_copy");
        e.label(&other);
    }
    ins(e, "strb w9, [x11], #1", "mov BYTE PTR [rcx], al");
    if !arm {
        e.instruction("inc rcx");                                               // the copied byte is written
    }
    abi::emit_jump(e, "__rt_diag_escape_html_copy");
    e.label("__rt_diag_escape_html_copied");
    ins(e, "add x20, x20, x22", "add r12, r14");
    abi::emit_jump(e, "__rt_diag_escape_html_replace");
    e.label("__rt_diag_escape_html_failed");
    ins(e, "mov x20, #0", "xor r12d, r12d");
    abi::emit_jump(e, "__rt_diag_escape_html_done");
    e.label("__rt_diag_escape_html_replace");
    ins(e, "mov x0, x19", "mov rdi, rbx");
    abi::emit_call_label(e, &e.target.extern_symbol("free"));
    ins(e, "mov x19, x23", "mov rbx, r15");
    // -- a producer that appended the location recorded where the text ends --
    let recorded = if arm { "x10" } else { "r10" };
    abi::emit_load_symbol_to_reg(e, recorded, "_rt_diag_warning_message_len", 0);
    ins(e, "cmp x10, #0", "test r10, r10");
    branch_equal(e, "__rt_diag_escape_html_done");
    ins(e, "add x10, x10, x22", "add r10, r14");
    abi::emit_store_reg_to_symbol(e, recorded, "_rt_diag_warning_message_len", 0);

    e.label("__rt_diag_escape_html_done");
    if arm {
        e.instruction("mov x0, x19");                                           // the message to use from now on
        e.instruction("mov x1, x20");                                           // its length
        e.instruction("ldp x23, x24, [sp, #48]");                               // restore the destination and prefix registers
        e.instruction("ldp x21, x22, [sp, #32]");                               // restore the index and growth registers
        e.instruction("ldp x19, x20, [sp, #16]");                               // restore the message pointer and length registers
        e.instruction("ldp x29, x30, [sp], #64");                               // close the frame
    } else {
        e.instruction("mov rax, rbx");                                          // the message to use from now on
        e.instruction("mov rdx, r12");                                          // its length
        e.instruction("add rsp, 8");                                            // drop the saved text start
        for register in ["r15", "r14", "r13", "r12", "rbx"] {
            e.instruction(&format!("pop {register}"));                          // restore a callee-saved walk register
        }
        e.instruction("pop rbp");                                               // close the frame
    }
    e.instruction("ret");                                                       // back to the dispatcher
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::{Platform, Target};

    /// Verifies both architectures emit the routine with every entity and release the old buffer.
    #[test]
    fn escapes_the_four_characters_on_every_target() {
        for target in [
            Target::new(Platform::MacOS, Arch::AArch64),
            Target::new(Platform::Linux, Arch::AArch64),
            Target::new(Platform::Linux, Arch::X86_64),
        ] {
            let mut e = Emitter::new(target);
            emit_diag_escape_html(&mut e);
            let asm = e.output();
            for (byte, _) in ENTITIES {
                assert!(asm.contains(&format!("__rt_diag_escape_html_copy_not_{byte}:")), "{target:?}");
            }
            let allocated = asm.find("malloc").expect("allocates the escaped copy");
            let freed = asm.find("free").expect("frees the original");
            assert!(allocated < freed, "{target:?}");
        }
    }
}
