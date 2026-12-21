//! Purpose:
//! Emits the `__rt_hash_bytes` runtime helper: the string-key hash of PHP array buckets.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::arrays`.
//! - `crate::codegen::frame::emit_main_prologue()` calls `__rt_hash_seed_init` once at startup.
//! - `__rt_hash_key_hash`, its only caller, for every string key a hash operation looks up.
//!
//! Key details:
//! - The value only chooses a bucket: PHP iteration order comes from the insertion links, so the
//!   function can change freely as long as every table is built and probed with the same one. No
//!   table is laid out at compile time with it (callable tables and labels have their own FNV).
//! - Callers treat the helper as frameless with a fixed clobber set -- `x0`/`x1`/`x2`/`x9`/`x10` on
//!   AArch64, `rax`/`rdi`/`rsi`/`rcx`/`r8` on x86_64 -- which the byte-wise FNV-1a it replaced
//!   defined, so the body stays inside that set.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Emits `__rt_hash_bytes`.
///
/// Consumes eight bytes per step (`h = (h ^ word) * K; h ^= h >> 29`), finishes the at most seven
/// remaining bytes one at a time, and ends with an avalanche so the LOW bits -- the ones a
/// power-of-two bucket index reads -- depend on every input byte. The byte-wise FNV-1a it replaced
/// spent six instructions and a serial multiply per byte; a 20-byte key now takes about 40% of that.
///
/// # ARM64 calling convention
/// - **Input**: `x1` = pointer to byte buffer, `x2` = byte length
/// - **Output**: `x0` = 64-bit hash value
///
/// # x86_64 Linux calling convention
/// - **Input**: `rdi` = pointer to byte buffer, `rsi` = byte length
/// - **Output**: `rax` = 64-bit hash value
pub fn emit_hash_bytes(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_hash_bytes_linux_x86_64(emitter);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: hash_bytes ---");
    emitter.label_global("__rt_hash_bytes");

    abi::emit_load_symbol_to_reg(emitter, "x0", "_hash_seed", 0);               // x0 = the per-process secret chosen at startup (0 in a library)
    emitter.instruction("movz x10, #0x08d3");                                   // fixed part of the seed = 0x243F6A8885A308D3
    emitter.instruction("movk x10, #0x85a3, lsl #16");
    emitter.instruction("movk x10, #0x6a88, lsl #32");
    emitter.instruction("movk x10, #0x243f, lsl #48");
    emitter.instruction("eor x0, x0, x10");                                     // secret ^ fixed part: attacker-chosen keys no longer collide predictably
    emitter.instruction("movz x9, #0x7c15");                                    // K = 0x9E3779B97F4A7C15, the odd golden-ratio multiplier
    emitter.instruction("movk x9, #0x7f4a, lsl #16");
    emitter.instruction("movk x9, #0x79b9, lsl #32");
    emitter.instruction("movk x9, #0x9e37, lsl #48");
    emitter.instruction("eor x0, x0, x2");                                      // the length separates keys that share a prefix
    emitter.instruction("mul x0, x0, x9");

    emitter.label("__rt_hash_bytes_word");
    emitter.instruction("cmp x2, #8");                                          // a whole 8-byte word left?
    emitter.instruction("b.lo __rt_hash_bytes_tail");
    emitter.instruction("ldr x10, [x1], #8");                                   // next word, unaligned loads are fine here
    emitter.instruction("eor x0, x0, x10");
    emitter.instruction("mul x0, x0, x9");
    emitter.instruction("eor x0, x0, x0, lsr #29");                             // pull the product's high bits back down
    emitter.instruction("sub x2, x2, #8");
    emitter.instruction("b __rt_hash_bytes_word");

    emitter.label("__rt_hash_bytes_tail");
    emitter.instruction("cmp x2, #4");                                          // at least a four-byte tail chunk left?
    emitter.instruction("b.lo __rt_hash_bytes_tail2");                          // no — try a two-byte tail chunk
    emitter.instruction("ldr w10, [x1], #4");                                   // load four tail bytes, advancing the cursor
    emitter.instruction("eor x0, x0, x10");
    emitter.instruction("mul x0, x0, x9");
    emitter.instruction("sub x2, x2, #4");
    emitter.label("__rt_hash_bytes_tail2");
    emitter.instruction("cmp x2, #2");                                          // at least a two-byte tail chunk left?
    emitter.instruction("b.lo __rt_hash_bytes_tail1");                          // no — finish with zero or one byte
    emitter.instruction("ldrh w10, [x1], #2");                                  // load two tail bytes, advancing the cursor
    emitter.instruction("eor x0, x0, x10");
    emitter.instruction("mul x0, x0, x9");
    emitter.instruction("sub x2, x2, #2");
    emitter.label("__rt_hash_bytes_tail1");
    emitter.instruction("cbz x2, __rt_hash_bytes_final");                       // no byte left
    emitter.instruction("ldrb w10, [x1]");                                      // the final trailing byte
    emitter.instruction("eor x0, x0, x10");
    emitter.instruction("mul x0, x0, x9");

    emitter.label("__rt_hash_bytes_final");
    emitter.instruction("eor x0, x0, x0, lsr #32");                             // avalanche: every input bit reaches the low bits
    emitter.instruction("mul x0, x0, x9");
    emitter.instruction("eor x0, x0, x0, lsr #29");
    emitter.instruction("ret");
}

/// Emits the x86_64 Linux variant of `__rt_hash_bytes`, the same function over `rdi`/`rsi`.
fn emit_hash_bytes_linux_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: hash_bytes ---");
    emitter.label_global("__rt_hash_bytes");

    abi::emit_load_symbol_to_reg(emitter, "rax", "_hash_seed", 0);              // rax = the per-process secret chosen at startup (0 in a library)
    emitter.instruction("mov rcx, 2611923443488327891");                        // fixed part of the seed = 0x243F6A8885A308D3
    emitter.instruction("xor rax, rcx");                                        // secret ^ fixed part: attacker-chosen keys no longer collide predictably
    emitter.instruction("mov r8, 11400714819323198485");                        // K = 0x9E3779B97F4A7C15, the odd golden-ratio multiplier
    emitter.instruction("xor rax, rsi");                                        // the length separates keys that share a prefix
    emitter.instruction("imul rax, r8");

    emitter.label("__rt_hash_bytes_word");
    emitter.instruction("cmp rsi, 8");                                          // a whole 8-byte word left?
    emitter.instruction("jb __rt_hash_bytes_tail");
    emitter.instruction("mov rcx, QWORD PTR [rdi]");                            // next word
    emitter.instruction("xor rax, rcx");
    emitter.instruction("imul rax, r8");
    emitter.instruction("mov rcx, rax");
    emitter.instruction("shr rcx, 29");
    emitter.instruction("xor rax, rcx");                                        // pull the product's high bits back down
    emitter.instruction("add rdi, 8");
    emitter.instruction("sub rsi, 8");
    emitter.instruction("jmp __rt_hash_bytes_word");

    emitter.label("__rt_hash_bytes_tail");
    emitter.instruction("cmp rsi, 4");                                          // at least a four-byte tail chunk left?
    emitter.instruction("jb __rt_hash_bytes_tail2");                            // no — try a two-byte tail chunk
    emitter.instruction("mov ecx, DWORD PTR [rdi]");                            // load four tail bytes
    emitter.instruction("xor rax, rcx");
    emitter.instruction("imul rax, r8");
    emitter.instruction("add rdi, 4");
    emitter.instruction("sub rsi, 4");
    emitter.label("__rt_hash_bytes_tail2");
    emitter.instruction("cmp rsi, 2");                                          // at least a two-byte tail chunk left?
    emitter.instruction("jb __rt_hash_bytes_tail1");                            // no — finish with zero or one byte
    emitter.instruction("movzx ecx, WORD PTR [rdi]");                           // load two tail bytes
    emitter.instruction("xor rax, rcx");
    emitter.instruction("imul rax, r8");
    emitter.instruction("add rdi, 2");
    emitter.instruction("sub rsi, 2");
    emitter.label("__rt_hash_bytes_tail1");
    emitter.instruction("test rsi, rsi");                                       // no byte left?
    emitter.instruction("jz __rt_hash_bytes_final");
    emitter.instruction("movzx ecx, BYTE PTR [rdi]");                           // the final trailing byte
    emitter.instruction("xor rax, rcx");
    emitter.instruction("imul rax, r8");

    emitter.label("__rt_hash_bytes_final");
    emitter.instruction("mov rcx, rax");                                        // avalanche: every input bit reaches the low bits
    emitter.instruction("shr rcx, 32");
    emitter.instruction("xor rax, rcx");
    emitter.instruction("imul rax, r8");
    emitter.instruction("mov rcx, rax");
    emitter.instruction("shr rcx, 29");
    emitter.instruction("xor rax, rcx");
    emitter.instruction("ret");
}

/// Emits `__rt_hash_seed_init`: fills `_hash_seed` with 64 random bits from the OS.
///
/// Runs once in the process entry, before any hash is built, and before a `--web` master forks
/// its workers (they share the seed of their master). A program that never reaches it, such as a
/// host-consumed library, keeps the zero seed and the previous fixed hash. Bucket choice never
/// shows in PHP's iteration order, which follows the insertion links, so seeding is invisible
/// except to an attacker precomputing colliding keys.
pub fn emit_hash_seed_init(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: hash_seed_init ---");
    emitter.label_global("__rt_hash_seed_init");
    if emitter.target.arch == Arch::X86_64 {
        emitter.instruction("push rbp");                                        // preserve the caller frame pointer
        emitter.instruction("mov rbp, rsp");                                    // establish a frame for the spill slot
        emitter.instruction("sub rsp, 16");                                     // reserve an aligned spill slot for the high half
        emitter.instruction("call __rt_random_u32");                            // rax = first 32 random bits
        emitter.instruction("mov QWORD PTR [rbp - 8], rax");                    // spill them across the second call
        emitter.instruction("call __rt_random_u32");                            // rax = second 32 random bits
        emitter.instruction("mov eax, eax");                                    // zero-extend the low half
        emitter.instruction("mov rcx, QWORD PTR [rbp - 8]");                    // reload the first half
        emitter.instruction("shl rcx, 32");                                     // move it into the high half
        emitter.instruction("or rax, rcx");                                     // rax = 64 random bits
        abi::emit_store_reg_to_symbol(emitter, "rax", "_hash_seed", 0);
        emitter.instruction("add rsp, 16");                                     // release the spill slot
        emitter.instruction("pop rbp");                                         // restore the caller frame pointer
        emitter.instruction("ret");                                             // return to the process entry
        return;
    }
    emitter.instruction("stp x29, x30, [sp, #-32]!");                           // save the frame pointer and return address, reserve a spill slot
    emitter.instruction("mov x29, sp");                                         // establish a frame
    emitter.instruction("bl __rt_random_u32");                                  // x0 = first 32 random bits
    emitter.instruction("str x0, [sp, #16]");                                   // spill them across the second call
    emitter.instruction("bl __rt_random_u32");                                  // x0 = second 32 random bits
    emitter.instruction("ldr x10, [sp, #16]");                                  // reload the first half
    emitter.instruction("lsl x10, x10, #32");                                   // move it into the high half
    emitter.instruction("orr x0, x0, x10");                                     // x0 = 64 random bits
    abi::emit_store_reg_to_symbol(emitter, "x0", "_hash_seed", 0);
    emitter.instruction("ldp x29, x30, [sp], #32");                             // restore the frame pointer and return address
    emitter.instruction("ret");                                                 // return to the process entry
}
