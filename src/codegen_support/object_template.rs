//! Purpose:
//! The shared allocation routine behind `new C(...)`: one call turns a per-class static template
//! into a live object.
//!
//! Called from:
//! - `codegen::lower_inst::objects::allocation_clone::emit_object_allocation_from_template`, at
//!   every fixed-class `new` whose class needs no per-object cells.
//! - `runtime::emitters::managed`, which emits the routine once.
//!
//! Key details:
//! - The template is data: `[payload size in bytes][payload image...]`. The image is exactly the
//!   bytes the inline sequence used to build one store at a time: the class id, every slot zeroed,
//!   the typed-uninitialized markers, and every literal default that needs no allocation (ints,
//!   bools, floats, static strings, nulls, tagged scalars). A `new` site is therefore three
//!   instructions however many properties the class has; before, it was one store per word plus one
//!   to three instructions per default (about 345 instructions for a seven-property class).
//! - Anything that allocates (array and enum defaults, boxed values) stays out of the template and
//!   is assigned by the class's `_class_propinit_<id>` thunk, which the site calls through the
//!   existing table.
//! - Contract: template address in the first argument register, object payload pointer in the
//!   integer result register. Clobbers the caller-saved registers, like the inline sequence did.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Emits `__rt_object_new_template` for the active target.
pub(crate) fn emit_object_new_template(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: object_new_template ---");
    emitter.label_global("__rt_object_new_template");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("stp x29, x30, [sp, #-16]!");                   // preserve frame linkage across the nested calls
            emitter.instruction("str x0, [sp, #-16]!");                         // keep the template while allocating
            emitter.instruction("ldr x0, [x0]");                                // payload size in bytes
            emitter.instruction("bl __rt_heap_alloc");                          // allocate the object payload
            emitter.instruction("mov x9, #4");                                  // heap kind 4 marks object instances for ownership helpers
            emitter.instruction("str x9, [x0, #-8]");                           // stamp the heap header before the payload
            emitter.instruction("bl __rt_object_handle_acquire");               // bind the new object to its PHP object handle
            emitter.instruction("ldr x1, [sp], #16");                           // reload the template
            emitter.instruction("ldr x2, [x1], #8");                            // payload size; x1 now points at the image
            emitter.instruction("ldr x3, [x1], #8");                            // first image word: the class id
            emitter.instruction("str x3, [x0]");                                // store it at payload offset zero
            emitter.instruction("add x4, x0, #8");                              // destination of the slot pairs
            emitter.instruction("sub x2, x2, #8");                              // bytes left after the class id
            let copy = "__rt_object_new_template_copy";
            let tail = "__rt_object_new_template_tail";
            let done = "__rt_object_new_template_done";
            emitter.label(copy);
            emitter.instruction("cmp x2, #16");                                 // a whole slot pair left?
            emitter.instruction(&format!("b.lo {tail}"));                       // no: only the trailing word, if any
            emitter.instruction("ldp x5, x6, [x1], #16");                       // load one slot pair from the image
            emitter.instruction("stp x5, x6, [x4], #16");                       // store it into the object
            emitter.instruction("sub x2, x2, #16");                             // one slot fewer to copy
            emitter.instruction(&format!("b {copy}"));                          // next slot
            emitter.label(tail);
            emitter.instruction(&format!("cbz x2, {done}"));                    // an even payload ends here
            emitter.instruction("ldr x5, [x1]");                                // the trailing property-hash word of the image
            emitter.instruction("str x5, [x4]");                                // ... into the object
            emitter.label(done);
            emitter.instruction("ldp x29, x30, [sp], #16");                     // restore frame linkage
            emitter.instruction("ret");                                         // return the object in x0
        }
        Arch::X86_64 => {
            emitter.instruction("push rbp");                                    // preserve the caller frame pointer
            emitter.instruction("mov rbp, rsp");                                // establish a frame that keeps the nested calls aligned
            emitter.instruction("sub rsp, 16");                                 // slot for the template, keeping 16-byte alignment
            // The template arrives in rdi, the first argument register both call sites load. Reading
            // rax took whatever the site left there (the `_php_site` record): every x86_64 `new`
            // allocated a garbage size and copied a garbage image (no class name, wrong slots).
            emitter.instruction("mov QWORD PTR [rsp], rdi");                    // keep the template while allocating
            emitter.instruction("mov rax, QWORD PTR [rdi]");                    // payload size in bytes
            emitter.instruction("call __rt_heap_alloc");                        // allocate the object payload
            emitter.instruction(&format!(
                "mov r10, 0x{:x}",
                crate::codegen_support::sentinels::x86_64_heap_kind_word(4)
            ));                                                                 // materialize the object heap kind word
            emitter.instruction("mov QWORD PTR [rax - 8], r10");                // stamp the heap header before the payload
            emitter.instruction("call __rt_object_handle_acquire");             // bind the new object to its PHP object handle
            emitter.instruction("mov rsi, QWORD PTR [rsp]");                    // reload the template
            emitter.instruction("mov rcx, QWORD PTR [rsi]");                    // payload size in bytes
            emitter.instruction("shr rcx, 3");                                  // ... as 8-byte words
            emitter.instruction("add rsi, 8");                                  // skip the size word: the image starts here
            emitter.instruction("mov rdi, rax");                                // destination: the object payload
            emitter.instruction("rep movsq");                                   // copy the image into the object
            emitter.instruction("leave");                                       // release the template slot and restore rbp
            emitter.instruction("ret");                                         // return the object in rax
        }
    }
}

/// Bytes of one `new $class` table record (see `dynamic_new_table`).
pub(crate) const DYNAMIC_NEW_RECORD_BYTES: usize = 64;

/// FNV-1a over the ASCII-lowercased bytes of a class name: the hash `__rt_dynamic_new_lookup`
/// computes at run time, so a name finds its slot whatever case the program spells it in.
pub(crate) fn dynamic_new_name_hash(name: &[u8]) -> u64 {
    name.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
        let folded = if byte.is_ascii_uppercase() { byte | 0x20 } else { *byte };
        (hash ^ u64::from(folded)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Slots of the open-addressed index over `count` records: a power of two at least twice the
/// count, so a probe always reaches an empty slot.
pub(crate) fn dynamic_new_index_slots(count: usize) -> usize {
    (count * 2).next_power_of_two().max(8)
}

/// Builds the index words of a record table: one word per slot holding the record's position plus
/// one (zero is an empty slot). `names` are the records' class names in table order; a name that
/// repeats (case-insensitively) keeps its FIRST record, as the linear scan it replaces did.
pub(crate) fn dynamic_new_index_words(names: &[&str]) -> Vec<u64> {
    let slots = dynamic_new_index_slots(names.len());
    let mask = slots - 1;
    let mut index = vec![0u64; slots];
    let mut seen = std::collections::HashSet::new();
    for (position, name) in names.iter().enumerate() {
        if !seen.insert(name.to_ascii_lowercase()) {
            continue;
        }
        let mut slot = dynamic_new_name_hash(name.as_bytes()) as usize & mask;
        while index[slot] != 0 {
            slot = (slot + 1) & mask;
        }
        index[slot] = position as u64 + 1;
    }
    index
}

/// Emits `__rt_dynamic_new_lookup(name ptr, name len, table, mask) -> record or 0`.
///
/// `table` is `[index: (mask + 1) words][records: 64 bytes each]`; the first two words of a record
/// are the class name's pointer and length. The name is hashed case-insensitively (see
/// [`dynamic_new_name_hash`]) and the open-addressed index is probed from the hash's slot: a probe
/// compares the candidate's length first and only then its bytes through `__rt_strcasecmp`, the
/// comparison the per-class ladder used. Everything else a record holds (template, constructor
/// descriptor, class id) is read by the caller. A lookup costs one hash of the name and, nearly
/// always, one comparison, however many classes the table holds.
pub(crate) fn emit_dynamic_new_lookup(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: dynamic_new_lookup ---");
    emitter.label_global("__rt_dynamic_new_lookup");
    let hash_loop = "__rt_dynamic_new_lookup_hash";
    let fold = "__rt_dynamic_new_lookup_nofold";
    let hashed = "__rt_dynamic_new_lookup_hashed";
    let probe = "__rt_dynamic_new_lookup_probe";
    let next = "__rt_dynamic_new_lookup_next";
    let hit = "__rt_dynamic_new_lookup_hit";
    let miss = "__rt_dynamic_new_lookup_miss";
    let done = "__rt_dynamic_new_lookup_done";
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("stp x29, x30, [sp, #-16]!");                   // preserve frame linkage across the nested compare
            emitter.instruction("stp x19, x20, [sp, #-16]!");                   // callee-saved lookup state
            emitter.instruction("stp x21, x22, [sp, #-16]!");                   // callee-saved lookup state
            emitter.instruction("stp x23, x24, [sp, #-16]!");                   // callee-saved lookup state
            emitter.instruction("str x25, [sp, #-16]!");                        // callee-saved candidate record
            emitter.instruction("mov x19, x0");                                 // wanted name pointer
            emitter.instruction("mov x20, x1");                                 // wanted name length
            emitter.instruction("mov x21, x2");                                 // index base
            emitter.instruction("mov x22, x3");                                 // index mask
            emitter.instruction("add x23, x22, #1");                            // index slots
            emitter.instruction("add x23, x21, x23, lsl #3");                   // the records follow the index
            emitter.instruction("mov x9, #0x2325");                             // FNV offset basis, bits 0-15
            emitter.instruction("movk x9, #0x8422, lsl #16");                   // FNV offset basis, bits 16-31
            emitter.instruction("movk x9, #0x9ce4, lsl #32");                   // FNV offset basis, bits 32-47
            emitter.instruction("movk x9, #0xcbf2, lsl #48");                   // FNV offset basis, bits 48-63
            emitter.instruction("mov x10, #0x01b3");                            // FNV prime, bits 0-15
            emitter.instruction("movk x10, #0x0100, lsl #32");                  // FNV prime, bits 32-47
            emitter.instruction("mov x11, x19");                                // hash cursor
            emitter.instruction("mov x12, x20");                                // bytes left to hash
            emitter.label(hash_loop);
            emitter.instruction(&format!("cbz x12, {hashed}"));                 // every byte hashed
            emitter.instruction("ldrb w13, [x11], #1");                         // the next name byte
            emitter.instruction("sub w14, w13, #65");                           // distance from 'A'
            emitter.instruction("cmp w14, #25");                                // is it an ASCII capital
            emitter.instruction(&format!("b.hi {fold}"));                       // not a capital: hash it as it is
            emitter.instruction("orr w13, w13, #0x20");                         // fold the capital to lower case
            emitter.label(fold);
            emitter.instruction("eor x9, x9, x13");                             // hash ^= byte
            emitter.instruction("mul x9, x9, x10");                             // hash *= prime
            emitter.instruction("sub x12, x12, #1");                            // one byte fewer
            emitter.instruction(&format!("b {hash_loop}"));                     // hash the next byte
            emitter.label(hashed);
            emitter.instruction("and x24, x9, x22");                            // the first slot to probe
            emitter.label(probe);
            emitter.instruction("ldr x9, [x21, x24, lsl #3]");                  // the slot's record position plus one
            emitter.instruction(&format!("cbz x9, {miss}"));                    // an empty slot ends the probe
            emitter.instruction("sub x9, x9, #1");                              // the record's position
            emitter.instruction(&format!("add x25, x23, x9, lsl #{}", DYNAMIC_NEW_RECORD_BYTES.trailing_zeros())); // the candidate record
            emitter.instruction("ldr x10, [x25, #8]");                          // this record's name length
            emitter.instruction("cmp x10, x20");                                // lengths differ: cannot match
            emitter.instruction(&format!("b.ne {next}"));                       // skip the byte comparison
            emitter.instruction("mov x1, x19");                                 // wanted name pointer
            emitter.instruction("mov x2, x20");                                 // wanted name length
            emitter.instruction("ldr x3, [x25]");                               // candidate name pointer
            emitter.instruction("mov x4, x10");                                 // candidate name length
            emitter.instruction("bl __rt_strcasecmp");                          // PHP class names compare case-insensitively
            emitter.instruction(&format!("cbz x0, {hit}"));                     // equal: this record
            emitter.label(next);
            emitter.instruction("add x24, x24, #1");                            // the next slot
            emitter.instruction("and x24, x24, x22");                           // wrap around the index
            emitter.instruction(&format!("b {probe}"));                         // keep probing
            emitter.label(hit);
            emitter.instruction("mov x0, x25");                                 // the matching record
            emitter.instruction(&format!("b {done}"));                          // return it
            emitter.label(miss);
            emitter.instruction("mov x0, #0");                                  // no record
            emitter.label(done);
            emitter.instruction("ldr x25, [sp], #16");                          // restore the candidate register
            emitter.instruction("ldp x23, x24, [sp], #16");                     // restore lookup state
            emitter.instruction("ldp x21, x22, [sp], #16");                     // restore lookup state
            emitter.instruction("ldp x19, x20, [sp], #16");                     // restore lookup state
            emitter.instruction("ldp x29, x30, [sp], #16");                     // restore frame linkage
            emitter.instruction("ret");                                         // return the record or 0
        }
        Arch::X86_64 => {
            emitter.instruction("push rbp");                                    // preserve the caller frame pointer
            emitter.instruction("mov rbp, rsp");                                // frame for the nested compare
            emitter.instruction("push r12");                                    // callee-saved lookup state
            emitter.instruction("push r13");                                    // callee-saved lookup state
            emitter.instruction("push r14");                                    // callee-saved lookup state
            emitter.instruction("push r15");                                    // callee-saved lookup state
            emitter.instruction("push rbx");                                    // callee-saved records base
            emitter.instruction("sub rsp, 24");                                 // slot, candidate record and alignment padding
            emitter.instruction("mov r12, rdi");                                // wanted name pointer
            emitter.instruction("mov r13, rsi");                                // wanted name length
            emitter.instruction("mov r14, rdx");                                // index base
            emitter.instruction("mov r15, rcx");                                // index mask
            emitter.instruction("lea rbx, [r15 + 1]");                          // index slots
            emitter.instruction("shl rbx, 3");                                  // index bytes
            emitter.instruction("add rbx, r14");                                // the records follow the index
            emitter.instruction("movabs rax, 0xcbf29ce484222325");              // FNV offset basis
            emitter.instruction("movabs r10, 0x100000001b3");                   // FNV prime
            emitter.instruction("mov r8, r12");                                 // hash cursor
            emitter.instruction("mov r9, r13");                                 // bytes left to hash
            emitter.label(hash_loop);
            emitter.instruction("test r9, r9");                                 // any byte left?
            emitter.instruction(&format!("jz {hashed}"));                       // every byte hashed
            emitter.instruction("movzx edx, BYTE PTR [r8]");                    // the next name byte
            emitter.instruction("lea ecx, [rdx - 65]");                         // distance from 'A'
            emitter.instruction("cmp ecx, 25");                                 // is it an ASCII capital
            emitter.instruction(&format!("ja {fold}"));                         // not a capital: hash it as it is
            emitter.instruction("or edx, 0x20");                                // fold the capital to lower case
            emitter.label(fold);
            emitter.instruction("xor rax, rdx");                                // hash ^= byte
            emitter.instruction("imul rax, r10");                               // hash *= prime
            emitter.instruction("inc r8");                                      // advance the cursor
            emitter.instruction("dec r9");                                      // one byte fewer
            emitter.instruction(&format!("jmp {hash_loop}"));                   // hash the next byte
            emitter.label(hashed);
            emitter.instruction("and rax, r15");                                // the first slot to probe
            emitter.instruction("mov QWORD PTR [rsp], rax");                    // keep the slot across the compare
            emitter.label(probe);
            emitter.instruction("mov rax, QWORD PTR [rsp]");                    // the slot being probed
            emitter.instruction("mov rdx, QWORD PTR [r14 + rax * 8]");          // the slot's record position plus one
            emitter.instruction("test rdx, rdx");                               // an empty slot ends the probe
            emitter.instruction(&format!("jz {miss}"));                         // no record matched
            emitter.instruction("dec rdx");                                     // the record's position
            emitter.instruction(&format!("shl rdx, {}", DYNAMIC_NEW_RECORD_BYTES.trailing_zeros())); // as a byte offset
            emitter.instruction("add rdx, rbx");                                // the candidate record
            emitter.instruction("mov QWORD PTR [rsp + 8], rdx");                // keep it across the compare
            emitter.instruction("mov rax, QWORD PTR [rdx + 8]");                // this record's name length
            emitter.instruction("cmp rax, r13");                                // lengths differ: cannot match
            emitter.instruction(&format!("jne {next}"));                        // skip the byte comparison
            emitter.instruction("mov rdi, r12");                                // wanted name pointer
            emitter.instruction("mov rsi, r13");                                // wanted name length
            emitter.instruction("mov rdx, QWORD PTR [rdx]");                    // candidate name pointer
            emitter.instruction("mov rcx, rax");                                // candidate name length
            emitter.instruction("call __rt_strcasecmp");                        // PHP class names compare case-insensitively
            emitter.instruction("test rax, rax");                               // zero = equal
            emitter.instruction(&format!("je {hit}"));                          // this record
            emitter.label(next);
            emitter.instruction("mov rax, QWORD PTR [rsp]");                    // the slot just probed
            emitter.instruction("inc rax");                                     // the next slot
            emitter.instruction("and rax, r15");                                // wrap around the index
            emitter.instruction("mov QWORD PTR [rsp], rax");                    // remember it
            emitter.instruction(&format!("jmp {probe}"));                       // keep probing
            emitter.label(hit);
            emitter.instruction("mov rax, QWORD PTR [rsp + 8]");                // the matching record
            emitter.instruction(&format!("jmp {done}"));                        // return it
            emitter.label(miss);
            emitter.instruction("xor eax, eax");                                // no record
            emitter.label(done);
            emitter.instruction("add rsp, 24");                                 // drop the lookup locals
            emitter.instruction("pop rbx");                                     // restore the records base register
            emitter.instruction("pop r15");                                     // restore lookup state
            emitter.instruction("pop r14");                                     // restore lookup state
            emitter.instruction("pop r13");                                     // restore lookup state
            emitter.instruction("pop r12");                                     // restore lookup state
            emitter.instruction("pop rbp");                                     // restore the caller frame pointer
            emitter.instruction("ret");                                         // return the record or 0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// The routine allocates, stamps the object heap kind, binds the handle and copies the image on
    /// every target.
    #[test]
    fn the_template_routine_allocates_stamps_binds_and_copies_on_every_target() {
        for name in ["macos-aarch64", "ios-arm64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            emit_object_new_template(&mut emitter);
            let asm = emitter.output();
            assert!(asm.contains("__rt_object_new_template:"), "{name}");
            assert!(asm.contains("__rt_heap_alloc"), "{name}");
            assert!(asm.contains("__rt_object_handle_acquire"), "{name}");
            let copy = if name == "linux-x86_64" { "rep movsq" } else { "stp x5, x6, [x4], #16" };
            assert!(asm.contains(copy), "{name}: {asm}");
        }
    }

    /// The template is read from the first argument register the call sites load (`x0`, `rdi`):
    /// the x86_64 arm read `rax`, the `_php_site` record the site had just published.
    #[test]
    fn the_template_routine_reads_the_template_from_the_first_argument_register() {
        let mut emitter = Emitter::new(Target::parse("linux-x86_64").unwrap());
        emit_object_new_template(&mut emitter);
        let asm = emitter.output();
        let first = asm
            .lines()
            .map(str::trim)
            .find(|line| line.contains("QWORD PTR [rsp]") && line.starts_with("mov"))
            .unwrap_or_default();
        assert!(first.ends_with("rdi"), "the template must come from rdi: {asm}");
        assert!(asm.contains("mov rax, QWORD PTR [rdi]"), "{asm}");
    }

    /// The lookup routine hashes the name case-insensitively, probes the index and compares the
    /// candidate's bytes case-insensitively on every target.
    #[test]
    fn the_lookup_routine_hashes_probes_and_compares_names_on_every_target() {
        for name in ["macos-aarch64", "ios-arm64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            emit_dynamic_new_lookup(&mut emitter);
            let asm = emitter.output();
            assert!(asm.contains("__rt_dynamic_new_lookup:"), "{name}");
            assert!(asm.contains("__rt_strcasecmp"), "{name}");
            assert!(asm.contains("__rt_dynamic_new_lookup_probe:"), "{name}");
            assert!(asm.contains("0x100000001b3") || asm.contains("#0x01b3"), "{name}: FNV prime");
        }
    }

    /// Every class name finds its record through the index, in any spelling of its case, and a
    /// repeated name keeps the first record (what the linear scan answered).
    #[test]
    fn the_index_finds_every_name_case_insensitively_and_keeps_the_first_duplicate() {
        let names = ["Foo", "Bar\\Baz", "qux", "FOO", "Quux", "a", "b", "c", "d"];
        let index = dynamic_new_index_words(&names);
        assert!(index.len().is_power_of_two() && index.len() >= names.len() * 2);
        let mask = index.len() - 1;
        let find = |wanted: &str| {
            let mut slot = dynamic_new_name_hash(wanted.as_bytes()) as usize & mask;
            while index[slot] != 0 {
                let position = index[slot] as usize - 1;
                if names[position].eq_ignore_ascii_case(wanted) {
                    return Some(position);
                }
                slot = (slot + 1) & mask;
            }
            None
        };
        assert_eq!(find("foo"), Some(0));
        assert_eq!(find("FOO"), Some(0));
        assert_eq!(find("bar\\baz"), Some(1));
        assert_eq!(find("QUUX"), Some(4));
        assert_eq!(find("missing"), None);
        assert_eq!(index.iter().filter(|word| **word != 0).count(), names.len() - 1);
    }
}
