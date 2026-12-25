//! Purpose:
//! Emits `__rt_preg_compile`, `__rt_preg_match_compiled` and `__rt_preg_free`: a PCRE2
//! pattern compiled once and matched against many subjects, for the `preg_grep()` prelude.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` with the regex runtime.
//!
//! Key details:
//! - `__rt_preg_compile` strips the delimiters, rejects the patterns PHP rejects before compiling, and
//!   compiles through `elephc_pcre2_v1_compile_len`, returning the opaque shim handle or `0`.
//!   Pattern and subject are both bounded by their byte lengths: a NUL is an ordinary byte.
//! - `__rt_preg_match_compiled` runs one exec through `__rt_preg_exec`, which records the
//!   call's own match error; a match or a failed match leaves `preg_last_error()` alone.
//!   It returns `1` (match), `0` (no match) or `-1` (match error).
//! - The handle stays owned by the caller until `__rt_preg_free`.

use elephc_builtin_contract::pcre_errors::PCRE2_SHIM_NOMATCH;

use crate::codegen_support::{emit::Emitter, platform::Arch};

/// Emits the three compiled-pattern helpers for the current target.
pub(crate) fn emit_preg_compiled(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => {
            emit_compile_aarch64(emitter);
            emit_match_aarch64(emitter);
            emit_free_aarch64(emitter);
        }
        Arch::X86_64 => {
            emit_compile_x86_64(emitter);
            emit_match_x86_64(emitter);
            emit_free_x86_64(emitter);
        }
    }
}

/// `__rt_preg_compile`: input `x1`/`x2` = pattern; output `x0` = handle, or `0` on failure.
fn emit_compile_aarch64(emitter: &mut Emitter) {
    let handle_off = 0;
    let slot_count_off = 8;
    let flags_off = 16;
    let body_ptr_off = 24;
    let body_len_off = 32;
    let stack_size = 64;
    let save_off = 48;
    emitter.blank();
    emitter.comment("--- runtime: preg_compile ---");
    emitter.label_global("__rt_preg_compile");
    // -- set up stack frame --
    emitter.instruction(&format!("sub sp, sp, #{stack_size}"));                 // allocate the handle, slot-count and flags spill slots
    emitter.instruction(&format!("stp x29, x30, [sp, #{save_off}]"));           // save frame pointer and return address
    emitter.instruction(&format!("add x29, sp, #{save_off}"));                  // set new frame pointer
    // -- strip delimiters and materialize the PCRE pattern --
    emitter.instruction("bl __rt_preg_strip");                                  // → x1=stripped, x2=len, x3=flags
    emitter.instruction("tbnz x3, #30, __rt_preg_compile_fail");                // PHP rejects this pattern before compiling it
    emitter.instruction(&format!("str x3, [sp, #{flags_off}]"));                // save the compile flags across the locale helper
    emitter.instruction(&format!("str x1, [sp, #{body_ptr_off}]"));             // save the stripped pattern pointer
    emitter.instruction(&format!("str x2, [sp, #{body_len_off}]"));             // save the stripped pattern length
    super::emit_prepare_regex_locale(emitter);
    // -- compile through the opaque Elephc shim --
    emitter.instruction(&format!("add x0, sp, #{handle_off}"));                 // pass opaque-handle output storage
    emitter.instruction(&format!("ldr x1, [sp, #{body_ptr_off}]"));             // pass the pattern body pointer
    emitter.instruction(&format!("ldr x2, [sp, #{body_len_off}]"));             // pass the authoritative pattern length
    emitter.instruction(&format!("ldr x3, [sp, #{flags_off}]"));                // pass PCRE2 POSIX compile flags from delimiter parsing
    emitter.instruction(&format!("add x4, sp, #{slot_count_off}"));             // receive the compiled match-slot count (unused)
    emitter.bl_c("elephc_pcre2_v1_compile_len");                                // compile by length so embedded NULs are preserved
    emitter.instruction("cbnz x0, __rt_preg_compile_fail");                     // a compile error returns the null handle
    emitter.instruction(&format!("ldr x0, [sp, #{handle_off}]"));               // return the compiled opaque handle
    emitter.instruction("b __rt_preg_compile_ret");                             // skip the failure path
    emitter.label("__rt_preg_compile_fail");
    emitter.instruction("mov x0, #0");                                          // the null handle marks an invalid pattern
    emitter.label("__rt_preg_compile_ret");
    emitter.instruction(&format!("ldp x29, x30, [sp, #{save_off}]"));           // restore frame pointer and return address
    emitter.instruction(&format!("add sp, sp, #{stack_size}"));                 // deallocate stack frame
    emitter.instruction("ret");                                                 // return the handle in x0
}

/// `__rt_preg_match_compiled`: input `x0` = handle, `x1`/`x2` = subject; output `x0` = 1/0/-1.
fn emit_match_aarch64(emitter: &mut Emitter) {
    let pair_off = 8;
    let stack_size = 48;
    let save_off = 32;
    emitter.blank();
    emitter.comment("--- runtime: preg_match_compiled ---");
    emitter.label_global("__rt_preg_match_compiled");
    // -- set up stack frame --
    emitter.instruction(&format!("sub sp, sp, #{stack_size}"));                 // allocate the handle and offset-pair slots
    emitter.instruction(&format!("stp x29, x30, [sp, #{save_off}]"));           // save frame pointer and return address
    emitter.instruction(&format!("add x29, sp, #{save_off}"));                  // set new frame pointer
    // -- execute one match with the compiled handle --
    emitter.instruction("cbnz x1, __rt_preg_match_compiled_subject");           // the empty string of a null or false cast has no pointer
    emitter.instruction(&format!("add x1, sp, #{pair_off}"));                   // any readable address serves a zero-length subject
    emitter.label("__rt_preg_match_compiled_subject");
    emitter.instruction(&format!("str xzr, [sp, #{pair_off}]"));                // REG_STARTEND start bound
    emitter.instruction(&format!("str x2, [sp, #{}]", pair_off + 8));           // REG_STARTEND end bound: the byte length, NULs included
    emitter.instruction("mov x2, #1");                                          // request only the full-match pair
    emitter.instruction(&format!("add x3, sp, #{pair_off}"));                   // receive one fixed signed-64-bit offset pair
    emitter.instruction("mov x4, #128");                                        // REG_STARTEND reads the subject in place by length
    super::preg_error_state::emit_exec_call(emitter);                           // execute and record this call's own match error
    // -- classify the shim status --
    emitter.instruction("cbz w0, __rt_preg_match_compiled_yes");                // status 0 is a match
    emitter.instruction(&format!("cmp w0, #{}", PCRE2_SHIM_NOMATCH));           // is this an ordinary failed match?
    emitter.instruction("b.eq __rt_preg_match_compiled_no");                    // a failed match is not an error
    emitter.instruction("mov x0, #-1");                                         // any other status is a recorded match error
    emitter.instruction("b __rt_preg_match_compiled_ret");                      // return the error sentinel
    emitter.label("__rt_preg_match_compiled_yes");
    emitter.instruction("mov x0, #1");                                          // matched → return 1
    emitter.instruction("b __rt_preg_match_compiled_ret");                      // return the match flag
    emitter.label("__rt_preg_match_compiled_no");
    emitter.instruction("mov x0, #0");                                          // no match → return 0
    emitter.label("__rt_preg_match_compiled_ret");
    emitter.instruction(&format!("ldp x29, x30, [sp, #{save_off}]"));           // restore frame pointer and return address
    emitter.instruction(&format!("add sp, sp, #{stack_size}"));                 // deallocate stack frame
    emitter.instruction("ret");                                                 // return the status in x0
}

/// `__rt_preg_free`: input `x0` = handle from `__rt_preg_compile`.
fn emit_free_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: preg_free ---");
    emitter.label_global("__rt_preg_free");
    emitter.instruction("stp x29, x30, [sp, #-16]!");                           // save frame pointer and return address
    emitter.instruction("mov x29, sp");                                         // establish the helper frame
    emitter.bl_c("elephc_pcre2_v1_free");                                       // release the compiled regex resources
    emitter.instruction("ldp x29, x30, [sp], #16");                             // restore frame pointer and return address
    emitter.instruction("ret");                                                 // return to the caller
}

/// `__rt_preg_compile`: input `rdi`/`rsi` = pattern; output `rax` = handle, or `0` on failure.
fn emit_compile_x86_64(emitter: &mut Emitter) {
    let handle_off = 0;
    let slot_count_off = 8;
    let flags_off = 16;
    let body_ptr_off = 24;
    let body_len_off = 32;
    let stack_size = 48;
    emitter.blank();
    emitter.comment("--- runtime: preg_compile ---");
    emitter.label_global("__rt_preg_compile");
    // -- set up stack frame --
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction(&format!("sub rsp, {stack_size}"));                     // reserve the handle, slot-count and flags spill slots
    // -- strip delimiters and materialize the PCRE pattern --
    emitter.instruction("mov rax, rdi");                                        // move the pattern pointer into the preg-strip input register
    emitter.instruction("mov rdx, rsi");                                        // move the pattern length into the preg-strip input register
    emitter.instruction("call __rt_preg_strip");                                // strip delimiters and collect the regex flags
    emitter.instruction("bt rcx, 30");                                          // did delimiter parsing reject the pattern?
    emitter.instruction("jc __rt_preg_compile_fail");                           // PHP rejects this pattern before compiling it
    emitter.instruction(&format!("mov QWORD PTR [rsp + {flags_off}], rcx"));    // save the compile flags across the locale helper
    emitter.instruction(&format!("mov QWORD PTR [rsp + {body_ptr_off}], rax")); // save the stripped pattern pointer
    emitter.instruction(&format!("mov QWORD PTR [rsp + {body_len_off}], rdx")); // save the stripped pattern length
    super::emit_prepare_regex_locale(emitter);
    // -- compile through the opaque Elephc shim --
    emitter.instruction(&format!("lea rdi, [rsp + {handle_off}]"));             // pass opaque-handle output storage
    emitter.instruction(&format!("mov rsi, QWORD PTR [rsp + {body_ptr_off}]")); // pass the pattern body pointer
    emitter.instruction(&format!("mov rdx, QWORD PTR [rsp + {body_len_off}]")); // pass the authoritative pattern length
    emitter.instruction(&format!("mov ecx, DWORD PTR [rsp + {flags_off}]"));    // pass PCRE2 POSIX compile flags from delimiter parsing
    emitter.instruction(&format!("lea r8, [rsp + {slot_count_off}]"));          // receive the compiled match-slot count (unused)
    emitter.bl_c("elephc_pcre2_v1_compile_len");                                // compile by length so embedded NULs are preserved
    emitter.instruction("test eax, eax");                                       // did the shim compile the pattern?
    emitter.instruction("jnz __rt_preg_compile_fail");                          // a compile error returns the null handle
    emitter.instruction(&format!("mov rax, QWORD PTR [rsp + {handle_off}]"));   // return the compiled opaque handle
    emitter.instruction("jmp __rt_preg_compile_ret");                           // skip the failure path
    emitter.label("__rt_preg_compile_fail");
    emitter.instruction("xor eax, eax");                                        // the null handle marks an invalid pattern
    emitter.label("__rt_preg_compile_ret");
    emitter.instruction(&format!("add rsp, {stack_size}"));                     // release the spill slots
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return the handle in rax
}

/// `__rt_preg_match_compiled`: input `rdi` = handle, `rsi`/`rdx` = subject; output `rax` = 1/0/-1.
fn emit_match_x86_64(emitter: &mut Emitter) {
    let pair_off = 8;
    let stack_size = 32;
    emitter.blank();
    emitter.comment("--- runtime: preg_match_compiled ---");
    emitter.label_global("__rt_preg_match_compiled");
    // -- set up stack frame --
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction(&format!("sub rsp, {stack_size}"));                     // reserve the handle and offset-pair slots
    // -- execute one match with the compiled handle --
    emitter.instruction("test rsi, rsi");                                       // the empty string of a null or false cast has no pointer
    emitter.instruction("jnz __rt_preg_match_compiled_subject");                // a real subject is read in place
    emitter.instruction(&format!("lea rsi, [rsp + {pair_off}]"));               // any readable address serves a zero-length subject
    emitter.label("__rt_preg_match_compiled_subject");
    emitter.instruction(&format!("mov QWORD PTR [rsp + {pair_off}], 0"));       // REG_STARTEND start bound
    emitter.instruction(&format!("mov QWORD PTR [rsp + {}], rdx", pair_off + 8)); // REG_STARTEND end bound: the byte length, NULs included
    emitter.instruction("mov edx, 1");                                          // request only the full-match pair
    emitter.instruction(&format!("lea rcx, [rsp + {pair_off}]"));               // receive one fixed signed-64-bit offset pair
    emitter.instruction("mov r8d, 128");                                        // REG_STARTEND reads the subject in place by length
    super::preg_error_state::emit_exec_call(emitter);                           // execute and record this call's own match error
    // -- classify the shim status --
    emitter.instruction("test eax, eax");                                       // is the status 0 (a match)?
    emitter.instruction("jz __rt_preg_match_compiled_yes");                     // status 0 is a match
    emitter.instruction(&format!("cmp eax, {}", PCRE2_SHIM_NOMATCH));           // is this an ordinary failed match?
    emitter.instruction("je __rt_preg_match_compiled_no");                      // a failed match is not an error
    emitter.instruction("mov rax, -1");                                         // any other status is a recorded match error
    emitter.instruction("jmp __rt_preg_match_compiled_ret");                    // return the error sentinel
    emitter.label("__rt_preg_match_compiled_yes");
    emitter.instruction("mov eax, 1");                                          // matched → return 1
    emitter.instruction("jmp __rt_preg_match_compiled_ret");                    // return the match flag
    emitter.label("__rt_preg_match_compiled_no");
    emitter.instruction("xor eax, eax");                                        // no match → return 0
    emitter.label("__rt_preg_match_compiled_ret");
    emitter.instruction(&format!("add rsp, {stack_size}"));                     // release the spill slots
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return the status in rax
}

/// `__rt_preg_free`: input `rdi` = handle from `__rt_preg_compile`.
fn emit_free_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: preg_free ---");
    emitter.label_global("__rt_preg_free");
    emitter.instruction("push rbp");                                            // keep the C call 16-byte aligned
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.bl_c("elephc_pcre2_v1_free");                                       // release the compiled regex resources
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return to the caller
}

#[cfg(test)]
mod tests {
    use super::emit_preg_compiled;
    use crate::codegen_support::emit::Emitter;
    use crate::codegen_support::platform::{Arch, Platform, Target};

    /// Pattern and subject are bounded by their byte lengths on every target: a C-string
    /// compile or subject copy would stop at the first NUL.
    #[test]
    fn test_preg_compiled_reads_pattern_and_subject_by_length() {
        for target in [
            Target::new(Platform::MacOS, Arch::AArch64),
            Target::new(Platform::Linux, Arch::AArch64),
            Target::new(Platform::Linux, Arch::X86_64),
        ] {
            let mut emitter = Emitter::new(target);
            emit_preg_compiled(&mut emitter);
            let asm = emitter.output();
            assert!(asm.contains("elephc_pcre2_v1_compile_len"), "{target:?}: {asm}");
            assert!(!asm.contains("__rt_cstr"), "{target:?}: {asm}");
            let startend = if target.arch == Arch::X86_64 { "mov r8d, 128" } else { "mov x4, #128" };
            assert!(asm.contains(startend), "{target:?}: {asm}");
        }
    }
}
