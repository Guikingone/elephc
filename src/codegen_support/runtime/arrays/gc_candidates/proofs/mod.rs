//! Purpose:
//! Proves retained graph liveness through current owning edges and freshly enumerated roots.
//!
//! Called from:
//! - Candidate preparation and explicit application bootstrap/request boundaries.
//!
//! Key details:
//! - Records are non-owning (node, parent, logical slot) spanning-tree edges in libc storage.
//! - Each prepare revalidates shared paths once; mutation and allocator reuse need no write barrier.
//! - Unproved nodes retain ordinary immediate candidate collection and destructor timing.

use super::{load, op, restore, save};
use crate::codegen_support::{abi, emit::Emitter, platform::Arch};

mod build;
mod edges;
mod callable_edges;
mod memo;
mod cost;

/// Emits cache construction, binary lookup and current-path validation on every target.
pub(super) fn emit(e: &mut Emitter) {
    edges::emit(e);
    callable_edges::emit(e);
    build::emit(e);
    memo::emit(e);
    cost::emit(e);
    emit_lookup(e);
    emit_valid(e);
}

/// Finds a borrowed proof record by exact payload base in the open-addressed index.
fn emit_lookup(e: &mut Emitter) {
    e.blank();
    e.comment("--- runtime: gc_proof_lookup ---");
    e.label_global("__rt_gc_proof_lookup");
    // -- probe the open-addressed payload index built beside the immutable records --
    match e.target.arch {
        Arch::AArch64 => {
            load(e, "x9", "r8", "_gc_proof_index");
            e.instruction("cbz x9, __rt_gc_proof_lookup_missing");              // no forest has been built yet
            load(e, "x10", "r9", "_gc_proof_index_mask");
            e.instruction("lsr x11, x0, #4");                                   // fold the aligned payload granule into the hash
            e.instruction("lsr x12, x0, #12");                                  // mix the higher address bits into the low half
            e.instruction("eor x11, x11, x12");                                 // combine both bit ranges
            e.instruction("and x11, x11, x10");                                 // select the initial index slot
            load(e, "x12", "r10", "_gc_proofs");
            e.label("__rt_gc_proof_lookup_loop");
            e.instruction("ldr x13, [x9, x11, lsl #3]");                        // load the stored record index plus one
            e.instruction("cbz x13, __rt_gc_proof_lookup_missing");             // an empty slot proves the key is absent
            e.instruction("sub x14, x13, #1");                                  // recover the sorted record index
            e.instruction("add x15, x14, x14, lsl #1");                         // scale the index by three pointer-sized fields
            e.instruction("add x15, x12, x15, lsl #3");                         // address the immutable proof record
            e.instruction("ldr x13, [x15]");                                    // read the record's exact payload identity
            e.instruction("cmp x0, x13");                                       // does this slot hold the requested payload base?
            e.instruction("b.eq __rt_gc_proof_lookup_found");                   // return the borrowed record and its memo index
            e.instruction("add x11, x11, #1");                                  // linear probing: advance to the next slot
            e.instruction("and x11, x11, x10");                                 // wrap the probe index inside the table
            e.instruction("b __rt_gc_proof_lookup_loop");                       // keep probing until the key or an empty slot is reached
            e.label("__rt_gc_proof_lookup_found");
            e.instruction("mov x0, x15");                                       // return the borrowed record without changing ownership
            e.instruction("mov x1, x14");                                       // return the record index for its parallel epoch word
            abi::emit_return(e);
        }
        Arch::X86_64 => {
            load(e, "x9", "r8", "_gc_proof_index");
            e.instruction("test r8, r8");                                       // has a proof forest been built yet?
            e.instruction("jz __rt_gc_proof_lookup_missing");                   // absent index means no cached paths exist
            load(e, "x10", "r9", "_gc_proof_index_mask");
            e.instruction("mov r11, rax");                                      // preserve the payload key while deriving its hash
            e.instruction("shr r11, 4");                                        // fold the aligned payload granule into the hash
            e.instruction("mov rcx, rax");                                      // preserve the payload key for the high-bit mix
            e.instruction("shr rcx, 12");                                       // mix the higher address bits into the low half
            e.instruction("xor r11, rcx");                                      // combine both bit ranges
            e.instruction("and r11, r9");                                       // select the initial index slot
            load(e, "x12", "r10", "_gc_proofs");
            e.label("__rt_gc_proof_lookup_loop");
            e.instruction("mov rcx, QWORD PTR [r8 + r11 * 8]");                 // load the stored record index plus one
            e.instruction("test rcx, rcx");                                     // an empty slot proves the key is absent
            e.instruction("jz __rt_gc_proof_lookup_missing");                   // stop probing at the first unused slot
            e.instruction("lea rdx, [rcx - 1]");                                // recover the sorted record index
            e.instruction("lea rsi, [rdx + rdx * 2]");                          // scale the index by three pointer-sized fields
            e.instruction("lea rsi, [r10 + rsi * 8]");                          // address the immutable proof record
            e.instruction("mov rdi, QWORD PTR [rsi]");                          // read the record's exact payload identity
            e.instruction("cmp rax, rdi");                                      // does this slot hold the requested payload base?
            e.instruction("je __rt_gc_proof_lookup_found");                     // return the borrowed record and its memo index
            e.instruction("add r11, 1");                                        // linear probing: advance to the next slot
            e.instruction("and r11, r9");                                       // wrap the probe index inside the table
            e.instruction("jmp __rt_gc_proof_lookup_loop");                     // keep probing until the key or an empty slot is reached
            e.label("__rt_gc_proof_lookup_found");
            e.instruction("mov rax, rsi");                                      // return the borrowed record without changing ownership
            e.instruction("mov rdi, rdx");                                      // return the record index for its parallel epoch word
            abi::emit_return(e);
        }
    }
    e.label("__rt_gc_proof_lookup_missing");
    abi::emit_load_int_immediate(e, abi::int_result_reg(e), 0);
    abi::emit_load_int_immediate(e, if e.target.arch == Arch::AArch64 { "x1" } else { "rdi" }, 0);
    abi::emit_return(e);
}

/// Returns the original payload only if every current owning edge reaches a current root.
fn emit_valid(e: &mut Emitter) {
    e.blank();
    e.comment("--- runtime: gc_proof_valid ---");
    // Candidate seeding has just validated the starting payload through the allocator
    // bitmap, so this entry skips repeating that exact validation on the first path step.
    e.label_global("__rt_gc_proof_valid_known");
    abi::emit_frame_prologue(e, 64);
    save(e, 0);
    save(e, 8);
    load(e, "x0", "rax", "_gc_proofs_count");
    abi::emit_branch_if_int_result_zero(e, "__rt_gc_proof_valid_missing");
    save(e, 16);
    restore(e, 8);
    abi::emit_jump(e, "__rt_gc_proof_valid_live_ok");
    // Keep the ordinary entry in the same linker atom as the known-live entry: its
    // branches target labels inside this body, which dead-stripping must not separate.
    e.label("__rt_gc_proof_valid");
    abi::emit_frame_prologue(e, 64);
    save(e, 0);
    save(e, 8);
    load(e, "x0", "rax", "_gc_proofs_count");
    op(e, "add x0, x0, #1", "add rax, 1", "bound path checks even if a cache invariant is violated");
    save(e, 16);
    // -- every proof terminates at an anchor re-established from real owning roots --
    e.label("__rt_gc_proof_valid_loop");
    restore(e, 16);
    op(e, "subs x0, x0, #1", "sub rax, 1", "consume one finite proof-path step");
    save(e, 16);
    abi::emit_branch_if_int_result_zero(e, "__rt_gc_proof_valid_missing");
    restore(e, 8);
    abi::emit_call_label(e, "__rt_gc_candidate_live");
    abi::emit_branch_if_int_result_zero(e, "__rt_gc_proof_valid_missing");
    e.label("__rt_gc_proof_valid_live_ok");
    load(e, "x9", "r10", "_gc_proofs_visited");
    op(e, "add x9, x9, #1", "add r10, 1", "count path validation as real collector work");
    abi::emit_store_reg_to_symbol(e, reg(e, "x9", "r10"), "_gc_proofs_visited", 0);
    op(e, "ldr x9, [x0, #-8]", "test DWORD PTR [rax - 8], 0x100000", "recognize a freshly proved global/static anchor");
    op(e, "tbnz x9, #20, __rt_gc_proof_valid_found", "jnz __rt_gc_proof_valid_found", "accept this path only after it reaches an actual current root");
    abi::emit_call_label(e, "__rt_gc_proof_lookup");
    abi::emit_branch_if_int_result_zero(e, "__rt_gc_proof_valid_missing");
    load(e, "x9", "r10", "_gc_proof_memos");
    op(e, "ldr x10, [x9, x1, lsl #3]", "mov r11, QWORD PTR [r10 + rdi * 8]", "inspect the outcome already established for this record in the current pass");
    load(e, "x9", "r10", "_gc_proof_epoch");
    op(e, "cmp x10, x9", "cmp r11, r10", "reuse an unproved prefix without treating it as dead");
    abi::emit_branch_if_equal_wide(e, "__rt_gc_proof_valid_memo_missing");
    op(e, "orr x9, x9, #1", "or r10, 1", "select the proved variant of this pass generation");
    op(e, "cmp x10, x9", "cmp r11, r10", "reuse a prefix whose actual current path already reached a root");
    abi::emit_branch_if_equal_wide(e, "__rt_gc_proof_valid_memo_found");
    op(e, "ldr x9, [x0, #16]", "mov r10, QWORD PTR [rax + 16]", "recover the logical slot rather than a stale entry-buffer address");
    op(e, "str x9, [sp, #24]", "mov QWORD PTR [rsp + 24], r10", "preserve the logical slot across parent-base validation");
    op(e, "ldr x0, [x0, #8]", "mov rax, QWORD PTR [rax + 8]", "follow the cache's non-owning spanning-tree parent");
    save(e, 32);
    abi::emit_call_label(e, "__rt_gc_candidate_live");
    abi::emit_branch_if_int_result_zero(e, "__rt_gc_proof_valid_missing");
    op(e, "ldr x1, [sp, #24]", "mov rdi, QWORD PTR [rsp + 24]", "provide the saved logical slot to the current-layout predicate");
    op(e, "ldr x2, [sp, #8]", "mov rsi, QWORD PTR [rsp + 8]", "require the slot to own this exact child identity");
    abi::emit_call_label(e, "__rt_gc_proof_edge");
    abi::emit_branch_if_int_result_zero(e, "__rt_gc_proof_valid_missing");
    restore(e, 32);
    save(e, 8);
    abi::emit_jump(e, "__rt_gc_proof_valid_loop");
    memo::finish(e);
    abi::emit_jump(e, "__rt_gc_proof_valid_exit");
    // A memo hit on the starting payload already carries this pass's outcome and needs no second
    // lookup to restamp its one-node prefix. A hit further along the walk must still stamp every
    // node walked so far, or later validations of the same deep prefix repeat the whole walk.
    e.label("__rt_gc_proof_valid_memo_found");
    op(e, "ldr x9, [sp]", "mov r10, QWORD PTR [rsp]", "recover the payload this validation started from");
    op(e, "ldr x10, [sp, #8]", "mov r11, QWORD PTR [rsp + 8]", "recover the payload whose memo outcome was just reused");
    op(e, "cmp x9, x10", "cmp r10, r11", "was the reused outcome the starting payload's own?");
    op(e, "b.ne __rt_gc_proof_valid_found", "jne __rt_gc_proof_valid_found", "stamp the walked prefix as proved when the hit was deeper in the path");
    restore(e, 0);
    abi::emit_jump(e, "__rt_gc_proof_valid_exit");
    e.label("__rt_gc_proof_valid_memo_missing");
    op(e, "ldr x9, [sp]", "mov r10, QWORD PTR [rsp]", "recover the payload this validation started from");
    op(e, "ldr x10, [sp, #8]", "mov r11, QWORD PTR [rsp + 8]", "recover the payload whose memo outcome was just reused");
    op(e, "cmp x9, x10", "cmp r10, r11", "was the reused outcome the starting payload's own?");
    op(e, "b.ne __rt_gc_proof_valid_missing", "jne __rt_gc_proof_valid_missing", "stamp the walked prefix as unproved when the hit was deeper in the path");
    abi::emit_load_int_immediate(e, abi::int_result_reg(e), 0);
    e.label("__rt_gc_proof_valid_exit");
    abi::emit_frame_restore(e, 64);
    abi::emit_return(e);
}

/// Selects a register whose value is already expressed in the target's runtime ABI.
fn reg<'a>(e: &Emitter, arm: &'a str, x86: &'a str) -> &'a str {
    if e.target.arch == Arch::AArch64 { arm } else { x86 }
}

/// Publishes a logical child slot only during cache construction, preserving visitor operands.
pub(crate) fn slot(e: &mut Emitter, name: &str, registers: Option<(&str, &str, i64)>, constant: i64) {
    let done = format!("__rt_gc_proof_slot_{name}_done");
    // -- ordinary marking and candidate traversal do not maintain proof metadata --
    load(e, "x17", "r11", "_gc_candidates_gathering");
    op(e, "cmp x17, #3", "cmp r11, 3", "publish edge metadata only while building the rooted cache");
    op(e, &format!("b.ne {done}"), &format!("jne {done}"), "preserve ordinary traversal without recording a cached edge");
    if e.target.arch == Arch::AArch64 {
        op(e, "stp x9, x10, [sp, #-16]!", "", "preserve live loop operands around symbol-address materialization");
    }
    if let Some((arm, x86, adjustment)) = registers {
        let source = if adjustment == 0 { reg(e, arm, x86) } else {
            op(e, &format!("sub x17, {arm}, #{}", -adjustment), &format!("lea r11, [{x86} {adjustment:+}]"), "locate the logical slot relative to the current declared layout");
            reg(e, "x17", "r11")
        };
        abi::emit_store_reg_to_symbol(e, source, "_gc_proof_slot", 0);
    } else {
        abi::emit_store_imm_to_symbol(e, "_gc_proof_slot", 0, constant);
    }
    if e.target.arch == Arch::AArch64 {
        op(e, "ldp x9, x10, [sp], #16", "", "restore all visitor loop operands before following the child");
    }
    e.label(&done);
}
