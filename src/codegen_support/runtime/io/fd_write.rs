//! Purpose:
//! Emits `__rt_fd_write`, a thin "write these bytes to a descriptor" dispatcher
//! that routes a synthetic userspace-wrapper fd (`>= 0x40000000`) into the
//! wrapper's `stream_write` and a normal fd straight to the `write` syscall.
//! Lets descriptor-writing builtins that emit raw `write` syscalls (e.g.
//! `fputcsv`) transparently support userspace wrappers.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via
//!   `crate::codegen_support::runtime::io`.
//! - `__rt_fputcsv`'s field/separator/quote/newline write sites.
//!
//! Key details:
//! - Same ABI as a bare `write(fd, buf, len)`: fd/buf/len in x0/x1/x2 (AArch64)
//!   or rdi/rsi/rdx (x86_64); returns the byte count in x0/rax. A wrapper fd
//!   tail-calls `__rt_user_wrapper_fwrite` (so its return / register contract is
//!   reused unchanged); a normal fd issues the platform `write` syscall.
//! - A `php://output` stream (`OUTPUT_STREAM_STAMP`) writes through `__rt_stdout_write`, so
//!   `ob_*` buffers and the `--web` response body receive its bytes as they do an `echo`.
//! - Leaf helper (no frame): the raw path syscalls then `ret`; the wrapper path
//!   tail-branches, preserving the caller's return address.

use crate::codegen_support::fd_tables::{self, FdTable};
use crate::codegen_support::{emit::Emitter, platform::Arch};

/// Emits `__rt_fd_write(fd, buf, len) -> bytes_written` and the `php://output` writer
/// `__rt_output_stream_write` it shares with `__rt_fwrite` (same registers), dispatching synthetic
/// wrapper descriptors to `__rt_user_wrapper_fwrite` and normal descriptors to
/// the `write` syscall.
pub fn emit_fd_write(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_fd_write_linux_x86_64(emitter);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: fd_write ---");
    emitter.label_global("__rt_fd_write");
    emitter.instruction("mov w9, #0x4000");                                     // load the high half of USER_WRAPPER_FD_BASE = 0x40000000
    emitter.instruction("lsl w9, w9, #16");                                     // shift into bits 30..16 to form 0x40000000
    emitter.instruction("cmp x0, x9");                                          // is this a synthetic user-wrapper fd?
    emitter.instruction("b.lt __rt_fd_write_real_fd");                          // not a wrapper fd → issue the real write syscall
    emitter.instruction("b __rt_user_wrapper_fwrite");                          // wrapper fd: tail-call stream_write (uncond → cross-atom safe)
    emitter.label("__rt_fd_write_real_fd");
    fd_tables::emit_fd_slot_address(emitter, FdTable::StreamOrigin, "x0", "x9", "x10");
    emitter.instruction("ldrb w9, [x9]");                                       // php:// origin stamp for this descriptor (0 past the table)
    emitter.instruction("tbz w9, #7, __rt_fd_write_raw");                       // every stream but php://output writes to its descriptor
    emitter.instruction("b __rt_output_stream_write");                          // php://output: hand the bytes to the output layer
    emitter.label("__rt_fd_write_raw");
    emitter.syscall_value(4);                                                   // normal fd: write(fd, buf, len) → x0 = bytes written
    emitter.instruction("ret");                                                 // return the byte count

    emitter.blank();
    emitter.comment("--- runtime: output_stream_write ---");
    emitter.label_global("__rt_output_stream_write");
    emitter.instruction("cbz x2, __rt_output_stream_write_empty");              // an empty write starts no output
    emitter.instruction("stp x29, x30, [sp, #-32]!");                           // frame for the output-layer call
    emitter.instruction("mov x29, sp");                                         // establish the helper frame pointer
    emitter.instruction("str x2, [sp, #16]");                                   // the whole span is always accepted
    emitter.instruction("mov x0, x1");                                          // output-layer pointer argument
    emitter.instruction("mov x1, x2");                                          // output-layer length argument
    emitter.instruction("bl __rt_stdout_write");                                // buffer, capture or print the bytes like an echo
    emitter.instruction("ldr x2, [sp, #16]");                                   // reload the byte count
    emitter.instruction("ldp x29, x30, [sp], #32");                             // restore the caller frame
    emitter.label("__rt_output_stream_write_empty");
    emitter.instruction("mov x0, x2");                                          // report every byte as written
    emitter.instruction("ret");                                                 // return the byte count
}

/// Emits the Linux x86_64 stream runtime helper for fd write.
fn emit_fd_write_linux_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: fd_write ---");
    emitter.label_global("__rt_fd_write");
    emitter.instruction("mov r9d, 0x40000000");                                 // USER_WRAPPER_FD_BASE
    emitter.instruction("cmp rdi, r9");                                         // is this a synthetic user-wrapper fd?
    emitter.instruction("jge __rt_user_wrapper_fwrite");                        // wrapper: tail-call stream_write (rdi=fd, rsi=ptr, rdx=len)
    fd_tables::emit_fd_slot_address(emitter, FdTable::StreamOrigin, "rdi", "r9", "r11");
    emitter.instruction("test BYTE PTR [r9], 0x80");                            // is this a php://output stream?
    emitter.instruction("jnz __rt_output_stream_write");                        // php://output: hand the bytes to the output layer
    emitter.instruction("mov eax, 1");                                          // syscall 1 = write on Linux x86_64
    emitter.instruction("syscall");                                             // normal fd: write(fd, buf, len) → rax = bytes written
    emitter.instruction("ret");                                                 // return the byte count

    emitter.blank();
    emitter.comment("--- runtime: output_stream_write ---");
    emitter.label_global("__rt_output_stream_write");
    emitter.instruction("test rdx, rdx");                                       // anything to write?
    emitter.instruction("jz __rt_output_stream_write_empty");                   // an empty write starts no output
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame pointer
    emitter.instruction("push rdx");                                            // the whole span is always accepted
    emitter.instruction("sub rsp, 8");                                          // keep the nested call 16-byte aligned
    emitter.instruction("mov rdi, rsi");                                        // output-layer pointer argument
    emitter.instruction("mov rsi, rdx");                                        // output-layer length argument
    emitter.instruction("call __rt_stdout_write");                              // buffer, capture or print the bytes like an echo
    emitter.instruction("mov rdx, QWORD PTR [rbp - 8]");                        // reload the byte count
    emitter.instruction("mov rsp, rbp");                                        // release the helper frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.label("__rt_output_stream_write_empty");
    emitter.instruction("mov rax, rdx");                                        // report every byte as written
    emitter.instruction("ret");                                                 // return the byte count
}
