//! Purpose:
//! PHP filter stamps for `php://filter` streams.
//!
//! Called from:
//! - `crate::codegen::lower_inst::builtins::io`.
//!
//! Key details:
//! - Preserves target-aware ABI handling, runtime calls, and result ownership.

use super::*;

/// Records `php://filter` read/write filter ids on a successfully opened resource.
pub(super) fn emit_php_filter_table_stamps(ctx: &mut FunctionContext<'_>, mode_bits: u8, filter_id: u8) {
    let done_label = ctx.next_label("php_filter_done");
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            ctx.emitter.instruction("ldr x9, [x0]");                            // load the boxed fopen result tag
            ctx.emitter.instruction("cmp x9, #9");                              // test whether fopen returned a resource
            ctx.emitter.instruction(&format!("b.ne {}", done_label));           // leave false results unmodified
            ctx.emitter.instruction("ldr x1, [x0, #8]");                        // load the descriptor payload from the boxed resource
            if mode_bits & 1 != 0 {
                abi::emit_symbol_address(ctx.emitter, "x9", "_stream_read_filters");
                ctx.emitter.instruction(&format!("mov w10, #{}", filter_id));   // materialize the php://filter read filter id
                ctx.emitter.instruction("strb w10, [x9, x1]");                  // attach the read filter to this descriptor
            }
            if mode_bits & 2 != 0 {
                abi::emit_symbol_address(ctx.emitter, "x9", "_stream_write_filters");
                ctx.emitter.instruction(&format!("mov w10, #{}", filter_id));   // materialize the php://filter write filter id
                ctx.emitter.instruction("strb w10, [x9, x1]");                  // attach the write filter to this descriptor
            }
            ctx.emitter.label(&done_label);
        }
        Arch::X86_64 => {
            ctx.emitter.instruction("mov r9, QWORD PTR [rax]");                 // load the boxed fopen result tag
            ctx.emitter.instruction("cmp r9, 9");                               // test whether fopen returned a resource
            ctx.emitter.instruction(&format!("jne {}", done_label));            // leave false results unmodified
            ctx.emitter.instruction("mov rcx, QWORD PTR [rax + 8]");            // load the descriptor payload from the boxed resource
            if mode_bits & 1 != 0 {
                abi::emit_symbol_address(ctx.emitter, "r8", "_stream_read_filters"); // read-filter table base
                ctx.emitter.instruction(
                    &format!("mov BYTE PTR [r8 + rcx], {}", filter_id)
                );                                                              // attach the read filter to this descriptor
            }
            if mode_bits & 2 != 0 {
                abi::emit_symbol_address(ctx.emitter, "r8", "_stream_write_filters"); // write-filter table base
                ctx.emitter.instruction(
                    &format!("mov BYTE PTR [r8 + rcx], {}", filter_id)
                );                                                              // attach the write filter to this descriptor
            }
            ctx.emitter.label(&done_label);
        }
    }
}
