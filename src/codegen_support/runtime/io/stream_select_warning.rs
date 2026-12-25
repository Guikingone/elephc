//! Purpose:
//! Emits `__rt_stream_select_failed`, which raises PHP's warning for a `select` the kernel
//! refused or a signal interrupted, and answers the -1 that `stream_select()` turns into false.
//!
//! Called from:
//! - `__rt_stream_select`, on its failure path only.
//!
//! Key details:
//! - Input: AArch64 x0 = errno, x1 = union of the descriptor bitmaps; x86_64 rdi / rsi.
//! - `max_fd` is the highest descriptor that was waited on, as PHP reports it.

use crate::codegen_support::{abi, emit::Emitter, platform::Arch};

/// The immutable fragments of the warning.
pub(crate) const STATIC_STRINGS: &[(&str, &str)] = &[
    ("_diag_select_prefix", "Warning: stream_select(): Unable to select ["),
    ("_diag_select_mid", "]: "),
    ("_diag_select_max", " (max_fd="),
    ("_diag_select_end", ")\n"),
];

/// Emits the warning builder for the emitter's architecture.
pub(super) fn emit_stream_select_failed(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: stream_select_failed ---");
    emitter.label_global("__rt_stream_select_failed");
    if emitter.target.arch == Arch::X86_64 {
        emit_x86_64(emitter);
    } else {
        emit_aarch64(emitter);
    }
}

/// Emits the AArch64 builder.
fn emit_aarch64(emitter: &mut Emitter) {
    emitter.instruction("sub sp, sp, #48");                                     // frame: [0]=errno [8]=max_fd [16]=text pointer [32]=linkage
    emitter.instruction("stp x29, x30, [sp, #32]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #32");                                    // establish the helper frame pointer
    emitter.instruction("str x0, [sp, #0]");                                    // keep errno across the warning fragments
    emitter.instruction("clz x9, x1");                                          // leading zeroes of the descriptor union
    emitter.instruction("mov x10, #63");                                        // highest bit index of the bitmap word
    emitter.instruction("subs x10, x10, x9");                                   // index of the highest descriptor waited on
    emitter.instruction("csel x10, x10, xzr, pl");                              // an empty union reports max_fd 0
    emitter.instruction("str x10, [sp, #8]");                                   // keep max_fd
    abi::emit_symbol_address(emitter, "x1", "_diag_select_prefix");
    emitter.instruction("mov x2, #44");                                         // fragment byte length
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append this fragment
    emitter.instruction("ldr x0, [sp, #0]");                                    // reload the number to print
    abi::emit_call_label(emitter, "__rt_itoa");                                 // x1/x2 = decimal text
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append the number
    abi::emit_symbol_address(emitter, "x1", "_diag_select_mid");
    emitter.instruction("mov x2, #3");                                          // fragment byte length
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append this fragment
    emitter.instruction("ldr x0, [sp, #0]");                                    // errno to describe
    emitter.bl_c("strerror");                                                   // x0 = C string describing errno
    emitter.instruction("str x0, [sp, #16]");                                   // keep the description across strlen()
    emitter.bl_c("strlen");                                                     // x0 = description byte length
    emitter.instruction("mov x2, x0");                                          // fragment byte length
    emitter.instruction("ldr x1, [sp, #16]");                                   // description pointer
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append the errno description
    abi::emit_symbol_address(emitter, "x1", "_diag_select_max");
    emitter.instruction("mov x2, #9");                                          // fragment byte length
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append this fragment
    emitter.instruction("ldr x0, [sp, #8]");                                    // reload the number to print
    abi::emit_call_label(emitter, "__rt_itoa");                                 // x1/x2 = decimal text
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append the number
    abi::emit_symbol_address(emitter, "x1", "_diag_select_end");
    emitter.instruction("mov x2, #2");                                          // fragment byte length
    abi::emit_call_label(emitter, "__rt_diag_warning");                         // dispatch the warning
    emitter.instruction("mov x0, #-1");                                         // stream_select() reports false
    emitter.instruction("ldp x29, x30, [sp, #32]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #48");                                     // release the frame
    emitter.instruction("ret");                                                 // return to the select helper
}

/// Emits the x86_64 builder.
fn emit_x86_64(emitter: &mut Emitter) {
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame pointer
    emitter.instruction("sub rsp, 32");                                         // [-8]=errno [-16]=max_fd [-24]=text pointer
    emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                        // keep errno across the warning fragments
    emitter.instruction("xor eax, eax");                                        // an empty union reports max_fd 0
    emitter.instruction("bsr rax, rsi");                                        // index of the highest descriptor waited on
    emitter.instruction("mov QWORD PTR [rbp - 16], rax");                       // keep max_fd
    abi::emit_symbol_address(emitter, "rdi", "_diag_select_prefix");
    emitter.instruction("mov esi, 44");                                         // fragment byte length
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append this fragment
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // reload the number to print
    abi::emit_call_label(emitter, "__rt_itoa");                                 // rax/rdx = decimal text
    emitter.instruction("mov rdi, rax");                                        // fragment pointer
    emitter.instruction("mov rsi, rdx");                                        // fragment byte length
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append the number
    abi::emit_symbol_address(emitter, "rdi", "_diag_select_mid");
    emitter.instruction("mov esi, 3");                                          // fragment byte length
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append this fragment
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // errno to describe
    emitter.bl_c("strerror");                                                   // rax = C string describing errno
    emitter.instruction("mov QWORD PTR [rbp - 24], rax");                       // keep the description across strlen()
    emitter.instruction("mov rdi, rax");                                        // C string to measure
    emitter.bl_c("strlen");                                                     // rax = description byte length
    emitter.instruction("mov rsi, rax");                                        // fragment byte length
    emitter.instruction("mov rdi, QWORD PTR [rbp - 24]");                       // description pointer
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append the errno description
    abi::emit_symbol_address(emitter, "rdi", "_diag_select_max");
    emitter.instruction("mov esi, 9");                                          // fragment byte length
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append this fragment
    emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                       // reload the number to print
    abi::emit_call_label(emitter, "__rt_itoa");                                 // rax/rdx = decimal text
    emitter.instruction("mov rdi, rax");                                        // fragment pointer
    emitter.instruction("mov rsi, rdx");                                        // fragment byte length
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // append the number
    abi::emit_symbol_address(emitter, "rdi", "_diag_select_end");
    emitter.instruction("mov esi, 2");                                          // fragment byte length
    abi::emit_call_label(emitter, "__rt_diag_warning");                         // dispatch the warning
    emitter.instruction("mov rax, -1");                                         // stream_select() reports false
    emitter.instruction("add rsp, 32");                                         // release the frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return to the select helper
}

#[cfg(test)]
mod tests {
    use super::super::emit_stream_select;
    use crate::codegen_support::emit::Emitter;
    use crate::codegen_support::platform::{Arch, Platform, Target};
    use crate::codegen_support::{generate_runtime_with_features, RuntimeFeatures};

    /// Returns the instructions of `asm` without comments, labels kept.
    fn code(asm: &str) -> Vec<String> {
        asm.lines()
            .map(|line| line.split("//").next().unwrap_or(""))
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty() && !line.starts_with(';') && !line.starts_with('@'))
            .collect()
    }

    /// The failure path of the wait is taken on the flag or sign each target reports it with.
    #[test]
    fn test_stream_select_tests_the_failure_each_target_reports() {
        for (target, branch) in [
            (Target::new(Platform::MacOS, Arch::AArch64), "b.cc __rt_stream_select_waited"),
            (Target::new(Platform::Linux, Arch::AArch64), "b.ge __rt_stream_select_waited"),
            (Target::new(Platform::Linux, Arch::X86_64), "jns __rt_stream_select_waited"),
        ] {
            let mut emitter = Emitter::new(target);
            emit_stream_select(&mut emitter);
            let asm = emitter.output();
            assert!(asm.contains(branch), "{target:?}: {asm}");
            assert!(asm.contains("__rt_stream_select_failed"), "{target:?}: {asm}");
        }
    }

    /// A Darwin failure is the carry flag and a positive errno, so no raw call of the whole
    /// runtime may order its result against a number: `cmp x0, #0` after `svc` is only
    /// sound for an equality test (success answers 0), and `cmn x0` never is.
    #[test]
    fn test_no_darwin_syscall_result_is_judged_by_its_sign() {
        let target = Target::new(Platform::MacOS, Arch::AArch64);
        let asm = generate_runtime_with_features(1 << 20, target, RuntimeFeatures::all());
        let lines = code(&asm);
        let ordered = ["b.lt", "b.le", "b.gt", "b.ge", "b.mi", "b.pl"];
        let mut offenders = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            if !line.starts_with("svc ") {
                continue;
            }
            let next = lines.get(index + 1).map(String::as_str).unwrap_or("");
            let after = lines.get(index + 2).map(String::as_str).unwrap_or("");
            let by_sign = next.starts_with("cmn x0,")
                || (next.starts_with("cmp x0,") && ordered.iter().any(|op| after.starts_with(op)));
            if by_sign {
                offenders.push(lines[index.saturating_sub(6)..index + 3].join(" | "));
            }
        }
        assert!(offenders.is_empty(), "{}", offenders.join("\n"));
    }
}
