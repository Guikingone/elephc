//! Purpose:
//! Emits the shared `__rt_include_frame_reader` that materializes the synthetic frame of a
//! statically inlined `require_once`/`include_once` body.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::managed` next to the backtrace helpers.
//! - The activation chain: `Op::IncludeFrameEnter` stores this label in the record's `[24]` word.
//!
//! Key details:
//! - The frame reader contract is the one every compiled PHP frame publishes: it receives the
//!   record in `x0`/`rdi`, the `debug_backtrace()` option mask in `x1`/`rsi`, and the print index
//!   in `x2`/`rdx`, and returns one OWNED BOXED Mixed cell holding the frame hash. Returning the
//!   hash payload instead of its box corrupts the trace array that consumes the answer.
//! - The record's `[16]` word carries this site's descriptor (the walkers only compare `[16]`
//!   with the record address to recognize an ownership guard), so one reader serves every site:
//!   `{file ptr, file len, line, info ptr, path ptr, path len}`. The first two words are also the
//!   `{ptr, len}` file record `__rt_backtrace_frame_hash` expects.
//! - `args` reproduces PHP's `require_once('<resolved path>')`, except for the innermost frame of
//!   a trace: php takes the path from the frame inside the include, and prints `require_once()`
//!   when the trace starts in the included file itself.
//! - The descriptor, the path string, and the function name are emitted into the module's data
//!   pool by `crate::codegen::lower_inst::core_includes`, so no allocation or copy of the path
//!   happens here.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;
use crate::types::PhpType;

/// Emits `__rt_include_frame_reader` and its builder for the target architecture.
pub fn emit_include_frame_reader(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => emit_include_frame_aarch64(emitter),
        Arch::X86_64 => emit_include_frame_x86_64(emitter),
    }
}

/// AArch64 reader and builder.
fn emit_include_frame_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: include_frame_reader ---");
    emitter.label_global("__rt_include_frame_reader");
    // -- the innermost record with a frame, past ownership guards and frameless activations --
    abi::emit_load_symbol_to_reg(emitter, "x9", "_exc_call_frame_top", 0);
    emitter.label("__rt_include_frame_scan");
    emitter.instruction("cbz x9, __rt_include_frame_scanned");                  // no record at all
    emitter.instruction("ldr x10, [x9, #16]");                                  // an ownership guard stores its own address here
    emitter.instruction("cmp x10, x9");                                         // is this record a guard?
    emitter.instruction("b.eq __rt_include_frame_scan_next");                   // it has no frame
    emitter.instruction("ldr x10, [x9, #24]");                                  // the activation's frame reader
    emitter.instruction("cbnz x10, __rt_include_frame_scanned");                // this is the innermost frame
    emitter.label("__rt_include_frame_scan_next");
    emitter.instruction("ldr x9, [x9]");                                        // the next record outwards
    emitter.instruction("b __rt_include_frame_scan");                           // keep looking
    emitter.label("__rt_include_frame_scanned");
    emitter.instruction("cmp x9, x0");                                          // does the trace start in the included file?
    emitter.instruction("cset x1, eq");                                         // then the frame has no `args`
    emitter.instruction("ldr x0, [x0, #16]");                                   // load this site's descriptor from the record
    emitter.instruction("b __rt_include_frame_build");                          // share the frame construction

    emitter.blank();
    emitter.label_global("__rt_include_frame_build");
    emitter.instruction("stp x29, x30, [sp, #-16]!");                           // preserve frame linkage and the return address
    emitter.instruction("mov x29, sp");                                         // establish the builder frame
    emitter.instruction("sub sp, sp, #48");                                     // reserve descriptor, options, args, array, string box
    emitter.instruction("str x0, [sp, #0]");                                    // [sp+0] the site descriptor
    emitter.instruction("str xzr, [sp, #16]");                                  // [sp+16] args = none
    emitter.instruction("cbnz x1, __rt_include_frame_args_done");               // the innermost frame names no path
    // php keeps an include frame's `args` even under DEBUG_BACKTRACE_IGNORE_ARGS: the flag
    // suppresses function arguments, and an include frame carries its resolved path instead.
    emitter.instruction("mov x0, #1");                                          // one argument
    emitter.instruction("mov x1, #8");                                          // one boxed Mixed word per value
    emitter.instruction("bl __rt_array_new");                                   // allocate the argument array
    crate::codegen_support::arrays::emit_array_value_type_stamp(emitter, "x0", &PhpType::Mixed);
    emitter.instruction("str x0, [sp, #24]");                                   // keep the array across the string boxing
    emitter.instruction("ldr x9, [sp, #0]");                                    // reload the descriptor
    emitter.instruction("ldp x1, x2, [x9, #32]");                               // the resolved include path
    emitter.instruction("mov x0, #1");                                          // runtime tag 1 = string
    emitter.instruction("bl __rt_mixed_from_value");                            // box the static path into a Mixed cell
    emitter.instruction("str x0, [sp, #32]");                                   // keep the box for its release
    emitter.instruction("mov x1, x0");                                          // the value the array retains
    emitter.instruction("ldr x0, [sp, #24]");                                   // the argument array
    emitter.instruction("bl __rt_array_push_refcounted");                       // append, retaining the box
    emitter.instruction("str x0, [sp, #16]");                                   // publish the final argument array
    emitter.instruction("ldr x0, [sp, #32]");                                   // reload the temporary box
    emitter.instruction("bl __rt_decref_mixed");                                // the array owns its own reference now
    emitter.label("__rt_include_frame_args_done");
    emitter.instruction("ldr x0, [sp, #0]");                                    // the descriptor is also the file record
    emitter.instruction("ldr x1, [x0, #16]");                                   // the include statement's line
    emitter.instruction("ldr x2, [x0, #24]");                                   // the function info record
    emitter.instruction("mov x3, #0");                                          // require_once has no receiver
    emitter.instruction("ldr x4, [sp, #16]");                                   // the argument array (or none)
    emitter.instruction("bl __rt_backtrace_frame_hash");                        // build the owned boxed frame hash
    emitter.instruction("add sp, sp, #48");                                     // release the builder slots
    emitter.instruction("ldp x29, x30, [sp], #16");                             // restore frame linkage and the return address
    emitter.instruction("ret");                                                 // return the boxed frame
}

/// x86_64 reader and builder.
fn emit_include_frame_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: include_frame_reader ---");
    emitter.label_global("__rt_include_frame_reader");
    // -- the innermost record with a frame, past ownership guards and frameless activations --
    abi::emit_load_symbol_to_reg(emitter, "r10", "_exc_call_frame_top", 0);
    emitter.label("__rt_include_frame_scan");
    emitter.instruction("test r10, r10");                                       // is there a record?
    emitter.instruction("jz __rt_include_frame_scanned");                       // no record at all
    emitter.instruction("cmp QWORD PTR [r10 + 16], r10");                       // an ownership guard stores its own address here
    emitter.instruction("je __rt_include_frame_scan_next");                     // it has no frame
    emitter.instruction("cmp QWORD PTR [r10 + 24], 0");                         // does the activation have a frame reader?
    emitter.instruction("jne __rt_include_frame_scanned");                      // this is the innermost frame
    emitter.label("__rt_include_frame_scan_next");
    emitter.instruction("mov r10, QWORD PTR [r10]");                            // the next record outwards
    emitter.instruction("jmp __rt_include_frame_scan");                         // keep looking
    emitter.label("__rt_include_frame_scanned");
    emitter.instruction("xor esi, esi");                                        // the frame names its path by default
    emitter.instruction("cmp r10, rdi");                                        // does the trace start in the included file?
    emitter.instruction("sete sil");                                            // then the frame has no `args`
    emitter.instruction("mov rdi, QWORD PTR [rdi + 16]");                       // load this site's descriptor from the record
    emitter.instruction("jmp __rt_include_frame_build");                        // share the frame construction

    emitter.blank();
    emitter.label_global("__rt_include_frame_build");
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the builder frame
    emitter.instruction("sub rsp, 48");                                         // reserve descriptor, options, args, array, string box
    emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                        // [rbp-8] the site descriptor
    emitter.instruction("mov QWORD PTR [rbp - 24], 0");                         // [rbp-24] args = none
    emitter.instruction("test rsi, rsi");                                       // is this the innermost frame?
    emitter.instruction("jnz __rt_include_frame_args_done");                    // it names no path
    // See the AArch64 sibling: php keeps an include frame's `args` under IGNORE_ARGS.
    emitter.instruction("mov rdi, 1");                                          // one argument
    emitter.instruction("mov rsi, 8");                                          // one boxed Mixed word per value
    emitter.instruction("call __rt_array_new");                                 // allocate the argument array
    crate::codegen_support::arrays::emit_array_value_type_stamp(emitter, "rax", &PhpType::Mixed);
    emitter.instruction("mov QWORD PTR [rbp - 32], rax");                       // keep the array across the string boxing
    emitter.instruction("mov r10, QWORD PTR [rbp - 8]");                        // reload the descriptor
    emitter.instruction("mov rdi, QWORD PTR [r10 + 32]");                       // the resolved include path pointer
    emitter.instruction("mov rsi, QWORD PTR [r10 + 40]");                       // the resolved include path length
    emitter.instruction("mov eax, 1");                                          // runtime tag 1 = string
    emitter.instruction("call __rt_mixed_from_value");                          // box the static path into a Mixed cell
    emitter.instruction("mov QWORD PTR [rbp - 40], rax");                       // keep the box for its release
    emitter.instruction("mov rsi, rax");                                        // the value the array retains
    emitter.instruction("mov rdi, QWORD PTR [rbp - 32]");                       // the argument array
    emitter.instruction("call __rt_array_push_refcounted");                     // append, retaining the box
    emitter.instruction("mov QWORD PTR [rbp - 24], rax");                       // publish the final argument array
    emitter.instruction("mov rax, QWORD PTR [rbp - 40]");                       // reload the temporary box into the x86_64 decref input register
    emitter.instruction("call __rt_decref_mixed");                              // the array owns its own reference now
    emitter.label("__rt_include_frame_args_done");
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // the descriptor is also the file record
    emitter.instruction("mov rsi, QWORD PTR [rdi + 16]");                       // the include statement's line
    emitter.instruction("mov rdx, QWORD PTR [rdi + 24]");                       // the function info record
    emitter.instruction("xor ecx, ecx");                                        // require_once has no receiver
    emitter.instruction("mov r8, QWORD PTR [rbp - 24]");                        // the argument array (or none)
    emitter.instruction("call __rt_backtrace_frame_hash");                      // build the owned boxed frame hash
    emitter.instruction("add rsp, 48");                                         // release the builder slots
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return the boxed frame
}

#[cfg(test)]
mod tests {
    use super::emit_include_frame_reader;
    use crate::codegen_support::emit::Emitter;
    use crate::codegen_support::platform::Target;

    /// Returns the instruction that precedes the builder's `__rt_decref_mixed` call on `target`.
    fn instruction_before_decref(target: &str) -> String {
        let mut emitter = Emitter::new(Target::parse(target).unwrap());
        emit_include_frame_reader(&mut emitter);
        let lines: Vec<String> = emitter
            .output()
            .lines()
            .map(|line| line.split("//").next().unwrap().trim().to_string())
            .filter(|line| !line.is_empty())
            .collect();
        let call = lines
            .iter()
            .position(|line| line.ends_with("__rt_decref_mixed"))
            .expect("the builder releases its temporary path box");
        lines[call - 1].clone()
    }

    /// The temporary path box reaches `__rt_decref_mixed` in its input register on every target:
    /// `rax` on linux-x86_64 (passing it in `rdi` released the argument array instead), `x0` on
    /// aarch64.
    #[test]
    fn test_include_frame_builder_releases_the_box_through_decref_input_register() {
        assert_eq!(
            instruction_before_decref("linux-x86_64"),
            "mov rax, QWORD PTR [rbp - 40]"
        );
        for target in ["macos-aarch64", "linux-aarch64"] {
            assert_eq!(instruction_before_decref(target), "ldr x0, [sp, #32]");
        }
    }
}
