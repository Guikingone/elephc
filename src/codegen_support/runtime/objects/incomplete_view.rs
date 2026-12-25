//! Purpose:
//! Emits the key views of a `__PHP_Incomplete_Class` property projection: the retained keys are
//! serialize's NUL-mangled ones, and PHP spells them differently for `foreach`, `json_encode()`,
//! `print_r()` and `var_dump()`.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()`.
//! - The incomplete-object arms of the `print_r`, `var_dump` and `json_encode` object renderers,
//!   and `__rt_object_to_foreach_hash` behind `foreach` over an object.
//!
//! Key details:
//! - `__rt_incomplete_view(hash, style)` consumes the projection and answers an owned hash with
//!   Mixed values. Style 0 is the bare name (`foreach`), 1 drops the mangled entries
//!   (`json_encode()`), 2 is `print_r`'s `name:Class:private`, 3 is `var_dump`'s key text with
//!   its quotes, `"name":"Class":private`.
//! - `get_object_vars()` and `(array)` keep the mangled keys and do not come here.

use crate::codegen_support::{abi, emit::Emitter, platform::Arch};

/// Bytes a rendered key can need beyond the mangled one: quotes and `:protected` / `:private`.
const KEY_PADDING: u64 = 24;

/// Emits `__rt_incomplete_view`, the two projection entries and the `var_dump` row walk.
pub(crate) fn emit_incomplete_view(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => {
            emit_projection_aarch64(emitter, "__rt_object_to_foreach_hash", 0);
            emit_projection_aarch64(emitter, "__rt_object_to_public_hash", 1);
            emit_view_aarch64(emitter);
            emit_vd_rows_aarch64(emitter);
        }
        Arch::X86_64 => {
            emit_projection_x86_64(emitter, "__rt_object_to_foreach_hash", 0);
            emit_projection_x86_64(emitter, "__rt_object_to_public_hash", 1);
            emit_view_x86_64(emitter);
            emit_vd_rows_x86_64(emitter);
        }
    }
}

/// Emits one AArch64 entry: `__rt_object_to_hash` (same registers) followed by the view of
/// `style` when the object is incomplete.
fn emit_projection_aarch64(emitter: &mut Emitter, label: &str, style: u64) {
    emitter.blank();
    emitter.comment("--- runtime: object property view ---");
    emitter.label_global(label);
    emitter.instruction("sub sp, sp, #32");                                     // frame: [0]=object [16]=linkage
    emitter.instruction("stp x29, x30, [sp, #16]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #16");                                    // establish the helper frame pointer
    emitter.instruction("str x0, [sp, #0]");                                    // keep the object across the projection
    emitter.instruction("bl __rt_object_to_hash");                              // x0 = owned property projection
    emitter.instruction("ldr x9, [sp, #0]");                                    // reload the object
    emitter.instruction(&format!("cbz x9, {label}_done"));                      // an absent object projects nothing to rewrite
    emitter.instruction("ldr x9, [x9]");                                        // load its class id
    emitter.instruction("cmn x9, #2");                                          // class id -2 marks an incomplete object
    emitter.instruction(&format!("b.ne {label}_done"));                         // other projections already carry their names
    emitter.instruction(&format!("mov x1, #{style}"));                          // select the key spelling
    emitter.instruction("bl __rt_incomplete_view");                             // x0 = rewritten projection
    emitter.label(&format!("{label}_done"));
    emitter.instruction("ldp x29, x30, [sp, #16]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #32");                                     // release the frame
    emitter.instruction("ret");                                                 // return the owned projection
}

/// Emits the AArch64 key rewrite.
fn emit_view_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: incomplete_view ---");
    emitter.label_global("__rt_incomplete_view");

    // Frame (128 bytes): [0]=source [8]=result [16]=cursor [24]=remaining [32]=style
    //   [40]=key ptr [48]=key len [56]=boxed value [64]=buffer (0 = none)
    //   [72]=class ptr [80]=class len [88]=name ptr [96]=name len [104]=entry cursor [112]=linkage
    emitter.instruction("sub sp, sp, #128");                                    // reserve the rewrite frame
    emitter.instruction("stp x29, x30, [sp, #112]");                            // save frame pointer and return address
    emitter.instruction("add x29, sp, #112");                                   // establish the rewrite frame pointer
    emitter.instruction("str x0, [sp, #0]");                                    // keep the source projection
    emitter.instruction("str x1, [sp, #32]");                                   // keep the key style
    emitter.instruction("str xzr, [sp, #16]");                                  // iterator cursor = 0
    emitter.instruction("ldr x9, [x0]");                                        // entry count of the projection
    emitter.instruction("str x9, [sp, #24]");                                   // entries left to copy
    emitter.instruction("mov x10, #4");                                         // smallest useful capacity
    emitter.instruction("cmp x9, x10");                                         // is the projection smaller than that?
    emitter.instruction("csel x0, x9, x10, hi");                                // capacity = max(count, 4)
    emitter.instruction("mov x1, #7");                                          // the result stores Mixed cells
    abi::emit_call_label(emitter, "__rt_hash_new");
    emitter.instruction("str x0, [sp, #8]");                                    // keep the result

    emitter.label("__rt_incomplete_view_loop");
    emitter.instruction("ldr x9, [sp, #24]");                                   // entries left
    emitter.instruction("cbz x9, __rt_incomplete_view_done");                   // every entry has been copied
    emitter.instruction("sub x9, x9, #1");                                      // consume one
    emitter.instruction("str x9, [sp, #24]");                                   // publish the remaining count
    emitter.instruction("ldr x0, [sp, #0]");                                    // source projection
    emitter.instruction("ldr x1, [sp, #16]");                                   // iterator cursor
    emitter.instruction("str x1, [sp, #104]");                                  // remember where this entry starts
    abi::emit_call_label(emitter, "__rt_hash_iter_next");                       // x0=cursor, x1/x2=key, x3/x4=value, x5=tag
    emitter.instruction("str x0, [sp, #16]");                                   // keep the next cursor
    emitter.instruction("str x1, [sp, #40]");                                   // keep the key pointer or integer
    emitter.instruction("str x2, [sp, #48]");                                   // keep the key length (-1 = integer)
    emitter.instruction("str xzr, [sp, #64]");                                  // no scratch key yet
    emitter.instruction("cmn x2, #1");                                          // integer key?
    emitter.instruction("b.eq __rt_incomplete_view_value");                     // integers keep their spelling
    emitter.instruction("cbz x2, __rt_incomplete_view_bare");                   // the empty name is not mangled
    emitter.instruction("ldrb w9, [x1]");                                       // first key byte
    emitter.instruction("cbnz w9, __rt_incomplete_view_bare");                  // a public name has no leading NUL
    emitter.instruction("ldr x9, [sp, #32]");                                   // key style
    emitter.instruction("cmp x9, #1");                                          // does this view hide non-public entries?
    emitter.instruction("b.eq __rt_incomplete_view_loop");                      // json_encode() skips them
    emitter.instruction("mov x10, #1");                                         // scan from the byte after the leading NUL
    emitter.label("__rt_incomplete_view_scan");
    emitter.instruction("cmp x10, x2");                                         // ran past the key?
    emitter.instruction("b.hs __rt_incomplete_view_bare");                      // a lone leading NUL is an ordinary name
    emitter.instruction("ldrb w9, [x1, x10]");                                  // next byte
    emitter.instruction("cbz w9, __rt_incomplete_view_split");                  // the NUL that ends the class part
    emitter.instruction("add x10, x10, #1");                                    // keep scanning
    emitter.instruction("b __rt_incomplete_view_scan");                         // until the separator

    emitter.label("__rt_incomplete_view_split");
    emitter.instruction("add x11, x1, #1");                                     // class part pointer
    emitter.instruction("sub x12, x10, #1");                                    // class part length
    emitter.instruction("stp x11, x12, [sp, #72]");                             // keep the class part
    emitter.instruction("add x11, x1, x10");                                    // separator address
    emitter.instruction("add x11, x11, #1");                                    // name pointer
    emitter.instruction("sub x12, x2, x10");                                    // bytes from the separator on
    emitter.instruction("sub x12, x12, #1");                                    // name length
    emitter.instruction("stp x11, x12, [sp, #88]");                             // keep the name
    emitter.instruction("ldr x9, [sp, #32]");                                   // key style
    emitter.instruction("cbnz x9, __rt_incomplete_view_render");                // print_r and var_dump annotate the name
    emitter.instruction("str x11, [sp, #40]");                                  // foreach keys on the bare name
    emitter.instruction("str x12, [sp, #48]");                                  // and its length
    emitter.instruction("b __rt_incomplete_view_value");                        // copy the value under it

    // -- public names: only var_dump() adds text (its quotes) --
    emitter.label("__rt_incomplete_view_bare");
    emitter.instruction("ldr x9, [sp, #32]");                                   // key style
    emitter.instruction("cmp x9, #3");                                          // var_dump() quotes every string key
    emitter.instruction("b.ne __rt_incomplete_view_value");                     // every other view keeps the name
    emitter.instruction("ldp x11, x12, [sp, #40]");                             // the public name
    emitter.instruction("stp x11, x12, [sp, #88]");                             // render it as the name part
    emitter.instruction("str xzr, [sp, #80]");                                  // with no class part

    emitter.label("__rt_incomplete_view_render");
    emitter.instruction("ldr x0, [sp, #48]");                                   // mangled key length
    emitter.instruction(&format!("add x0, x0, #{KEY_PADDING}"));                // room for quotes and the visibility word
    abi::emit_call_label(emitter, "__rt_heap_alloc");                           // scratch key, released after the insert
    emitter.instruction("str x0, [sp, #64]");                                   // keep the scratch block
    emitter.instruction("mov x9, x0");                                          // write cursor
    emitter.instruction("ldr x13, [sp, #32]");                                  // key style
    emitter.instruction("cmp x13, #3");                                         // var_dump() opens a quote
    emitter.instruction("b.ne __rt_incomplete_view_name");                      // print_r writes the name alone
    emitter.instruction("mov w10, #34");                                        // '\"'
    emitter.instruction("strb w10, [x9], #1");                                  // open the name
    emitter.label("__rt_incomplete_view_name");
    emitter.instruction("ldp x11, x12, [sp, #88]");                             // name part
    emit_copy_aarch64(emitter, "__rt_incomplete_view_name_copy");
    emitter.instruction("cmp x13, #3");                                         // var_dump() closes the quote
    emitter.instruction("b.ne __rt_incomplete_view_class");                     // print_r goes straight to the class
    emitter.instruction("mov w10, #34");                                        // '\"'
    emitter.instruction("strb w10, [x9], #1");                                  // close the name
    emitter.label("__rt_incomplete_view_class");
    emitter.instruction("ldp x11, x12, [sp, #72]");                             // class part
    emitter.instruction("cbz x12, __rt_incomplete_view_rendered");              // a public name carries no annotation
    emitter.instruction("mov w10, #58");                                        // ':'
    emitter.instruction("strb w10, [x9], #1");                                  // separate the annotation
    emitter.instruction("cmp x12, #1");                                         // a one-byte class part may be '*'
    emitter.instruction("b.ne __rt_incomplete_view_private");                   // longer parts name the declaring class
    emitter.instruction("ldrb w10, [x11]");                                     // the class part byte
    emitter.instruction("cmp w10, #42");                                        // '*' marks a protected property
    emitter.instruction("b.ne __rt_incomplete_view_private");                   // a one-letter class is private
    abi::emit_symbol_address(emitter, "x11", "_incomplete_view_protected");
    emitter.instruction("mov x12, #9");                                         // len("protected")
    emit_copy_aarch64(emitter, "__rt_incomplete_view_protected_copy");
    emitter.instruction("b __rt_incomplete_view_rendered");                     // the key is complete
    emitter.label("__rt_incomplete_view_private");
    emitter.instruction("cmp x13, #3");                                         // var_dump() quotes the class
    emitter.instruction("b.ne __rt_incomplete_view_class_name");                // print_r does not
    emitter.instruction("mov w10, #34");                                        // '\"'
    emitter.instruction("strb w10, [x9], #1");                                  // open the class
    emitter.label("__rt_incomplete_view_class_name");
    emit_copy_aarch64(emitter, "__rt_incomplete_view_class_copy");
    emitter.instruction("cmp x13, #3");                                         // var_dump() closes the quote
    emitter.instruction("b.ne __rt_incomplete_view_private_word");              // print_r does not
    emitter.instruction("mov w10, #34");                                        // '\"'
    emitter.instruction("strb w10, [x9], #1");                                  // close the class
    emitter.label("__rt_incomplete_view_private_word");
    abi::emit_symbol_address(emitter, "x11", "_incomplete_view_private");
    emitter.instruction("mov x12, #8");                                         // len(":private")
    emit_copy_aarch64(emitter, "__rt_incomplete_view_private_copy");

    emitter.label("__rt_incomplete_view_rendered");
    emitter.instruction("ldr x10, [sp, #64]");                                  // scratch block
    emitter.instruction("str x10, [sp, #40]");                                  // it is the key
    emitter.instruction("sub x9, x9, x10");                                     // rendered length
    emitter.instruction("str x9, [sp, #48]");                                   // keep it

    // -- copy the value as an owned Mixed cell --
    emitter.label("__rt_incomplete_view_value");
    emitter.instruction("ldr x0, [sp, #0]");                                    // source projection
    emitter.instruction("ldr x1, [sp, #104]");                                  // cursor of this entry
    abi::emit_call_label(emitter, "__rt_hash_iter_next");                       // x3/x4=value words, x5=tag
    abi::emit_call_label(emitter, "__rt_hash_entry_deref");                     // look through a reference cell
    emitter.instruction("cmp x5, #7");                                          // already a boxed Mixed cell?
    emitter.instruction("b.ne __rt_incomplete_view_box");                       // raw payloads are boxed here
    emitter.instruction("str x3, [sp, #56]");                                   // keep the shared cell
    emitter.instruction("mov x0, x3");                                          // cell to retain
    abi::emit_call_label(emitter, "__rt_incref");                               // the result owns one reference
    emitter.instruction("b __rt_incomplete_view_insert");                       // store it
    emitter.label("__rt_incomplete_view_box");
    emitter.instruction("mov x0, x5");                                          // value tag
    emitter.instruction("mov x1, x3");                                          // low payload word
    emitter.instruction("mov x2, x4");                                          // high payload word
    abi::emit_call_label(emitter, "__rt_mixed_from_value");                     // x0 = owned cell
    emitter.instruction("str x0, [sp, #56]");                                   // keep the new cell

    emitter.label("__rt_incomplete_view_insert");
    emitter.instruction("ldr x0, [sp, #8]");                                    // result table
    emitter.instruction("ldp x1, x2, [sp, #40]");                               // rewritten key
    emitter.instruction("ldr x3, [sp, #56]");                                   // owned cell
    emitter.instruction("mov x4, #0");                                          // Mixed payloads have no high word
    emitter.instruction("mov x5, #7");                                          // value tag 7 = Mixed
    abi::emit_call_label(emitter, "__rt_hash_set");                             // insert, persisting a string key
    emitter.instruction("str x0, [sp, #8]");                                    // the table may have grown
    emitter.instruction("ldr x0, [sp, #64]");                                   // scratch key block
    emitter.instruction("cbz x0, __rt_incomplete_view_loop");                   // nothing to release
    abi::emit_call_label(emitter, "__rt_heap_free");                            // release the rendered key
    emitter.instruction("b __rt_incomplete_view_loop");                         // continue with the next entry

    emitter.label("__rt_incomplete_view_done");
    emitter.instruction("ldr x0, [sp, #0]");                                    // the consumed projection
    abi::emit_call_label(emitter, "__rt_hash_free_deep");                       // release it
    emitter.instruction("ldr x0, [sp, #8]");                                    // the rewritten projection
    emitter.instruction("ldp x29, x30, [sp, #112]");                            // restore frame pointer and return address
    emitter.instruction("add sp, sp, #128");                                    // release the rewrite frame
    emitter.instruction("ret");                                                 // return the owned result
}

/// Copies `x12` bytes from `x11` to the cursor `x9`, advancing both (AArch64).
fn emit_copy_aarch64(emitter: &mut Emitter, label: &str) {
    emitter.label(label);
    emitter.instruction(&format!("cbz x12, {label}_end"));                      // no bytes left
    emitter.instruction("ldrb w10, [x11], #1");                                 // read one byte
    emitter.instruction("strb w10, [x9], #1");                                  // write it
    emitter.instruction("sub x12, x12, #1");                                    // count it
    emitter.instruction(&format!("b {label}"));                                 // continue copying
    emitter.label(&format!("{label}_end"));
}

/// Emits AArch64 `__rt_vd_incomplete_rows`: `var_dump()`'s body of an incomplete object, whose
/// style-3 keys already carry their quotes.
fn emit_vd_rows_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: vd_incomplete_rows ---");
    emitter.label_global("__rt_vd_incomplete_rows");

    // Frame (64 bytes): [0]=hash [8]=cursor [16]=remaining [24]=key ptr [32]=key len [48]=linkage
    emitter.instruction("sub sp, sp, #64");                                     // reserve the row-walk frame
    emitter.instruction("stp x29, x30, [sp, #48]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #48");                                    // establish the row-walk frame pointer
    emitter.instruction("str x0, [sp, #0]");                                    // keep the projection
    emitter.instruction("str xzr, [sp, #8]");                                   // iterator cursor = 0
    emitter.instruction("ldr x9, [x0]");                                        // entry count
    emitter.instruction("str x9, [sp, #16]");                                   // entries left to print

    emitter.label("__rt_vd_incomplete_loop");
    emitter.instruction("ldr x9, [sp, #16]");                                   // entries left
    emitter.instruction("cbz x9, __rt_vd_incomplete_done");                     // every row is printed
    emitter.instruction("sub x9, x9, #1");                                      // consume one
    emitter.instruction("str x9, [sp, #16]");                                   // publish the remaining count
    emitter.instruction("ldr x0, [sp, #0]");                                    // projection
    emitter.instruction("ldr x1, [sp, #8]");                                    // iterator cursor
    abi::emit_call_label(emitter, "__rt_hash_iter_next");                       // x1/x2=key, x3/x4=value, x5=tag
    emitter.instruction("str x0, [sp, #8]");                                    // keep the next cursor
    emitter.instruction("stp x1, x2, [sp, #24]");                               // keep the key
    emitter.instruction("str x3, [sp, #40]");                                   // keep the boxed value
    emitter.instruction("cmn x2, #1");                                          // integer key?
    emitter.instruction("b.ne __rt_vd_incomplete_string_key");                  // names print their own quotes
    emitter.instruction("mov x11, x1");                                         // integer key for the indexed helper
    abi::emit_call_label(emitter, "__rt_var_dump_emit_indexed_key");            // `[N]=>`
    emitter.instruction("b __rt_vd_incomplete_value");                          // print the value
    emitter.label("__rt_vd_incomplete_string_key");
    abi::emit_call_label(emitter, "__rt_vd_pad");                               // indent the row
    abi::emit_symbol_address(emitter, "x1", "_vd_str_key_open");
    emitter.instruction("mov x2, #1");                                          // only the `[`
    abi::emit_call_label(emitter, "__rt_vd_write");                             // open the key
    emitter.instruction("ldp x1, x2, [sp, #24]");                               // rendered key text
    abi::emit_call_label(emitter, "__rt_vd_write");                             // write it
    abi::emit_symbol_address(emitter, "x1", "_vd_str_key_close");
    emitter.instruction("add x1, x1, #1");                                      // skip the closing quote
    emitter.instruction("mov x2, #4");                                          // `]=>` and the newline
    abi::emit_call_label(emitter, "__rt_vd_write");                             // close the key

    emitter.label("__rt_vd_incomplete_value");
    emitter.instruction("mov x0, #7");                                          // every value is a Mixed cell
    emitter.instruction("ldr x1, [sp, #40]");                                   // the cell
    emitter.instruction("mov x2, #0");                                          // no high word
    abi::emit_call_label(emitter, "__rt_var_dump_value");                       // `TYPE(VAL)`
    emitter.instruction("b __rt_vd_incomplete_loop");                           // next row

    emitter.label("__rt_vd_incomplete_done");
    emitter.instruction("ldp x29, x30, [sp, #48]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #64");                                     // release the row-walk frame
    emitter.instruction("ret");                                                 // return to the var_dump caller
}

/// Emits one x86_64 entry: `__rt_object_to_hash` (same registers) followed by the view of
/// `style` when the object is incomplete.
fn emit_projection_x86_64(emitter: &mut Emitter, label: &str, style: u64) {
    emitter.blank();
    emitter.comment("--- runtime: object property view ---");
    emitter.label_global(label);
    emitter.instruction("push rbp");                                            // save the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("sub rsp, 16");                                         // one aligned slot for the object
    emitter.instruction("mov QWORD PTR [rbp - 8], rax");                        // keep the object across the projection
    emitter.instruction("call __rt_object_to_hash");                            // rax = owned property projection
    emitter.instruction("mov r10, QWORD PTR [rbp - 8]");                        // reload the object
    emitter.instruction("test r10, r10");                                       // is there an object?
    emitter.instruction(&format!("jz {label}_done"));                           // an absent object projects nothing to rewrite
    emitter.instruction("cmp QWORD PTR [r10], -2");                             // class id -2 marks an incomplete object
    emitter.instruction(&format!("jne {label}_done"));                          // other projections already carry their names
    emitter.instruction(&format!("mov rdx, {style}"));                          // select the key spelling
    emitter.instruction("call __rt_incomplete_view");                           // rax = rewritten projection
    emitter.label(&format!("{label}_done"));
    emitter.instruction("mov rsp, rbp");                                        // release the frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return the owned projection
}

/// Emits the x86_64 key rewrite (`rax` = projection, `rdx` = style, result in `rax`).
fn emit_view_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: incomplete_view ---");
    emitter.label_global("__rt_incomplete_view");

    // Frame: [-8]=source [-16]=result [-24]=cursor [-32]=remaining [-40]=style
    //   [-48]=key ptr [-56]=key len [-64]=boxed value [-72]=buffer (0 = none)
    //   [-80]=class ptr [-88]=class len [-96]=name ptr [-104]=name len [-112]=entry cursor
    emitter.instruction("push rbp");                                            // save the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the rewrite frame
    emitter.instruction("sub rsp, 128");                                        // reserve the rewrite slots
    emitter.instruction("mov QWORD PTR [rbp - 8], rax");                        // keep the source projection
    emitter.instruction("mov QWORD PTR [rbp - 40], rdx");                       // keep the key style
    emitter.instruction("mov QWORD PTR [rbp - 24], 0");                         // iterator cursor = 0
    emitter.instruction("mov rdi, QWORD PTR [rax]");                            // entry count of the projection
    emitter.instruction("mov QWORD PTR [rbp - 32], rdi");                       // entries left to copy
    emitter.instruction("mov rsi, 4");                                          // smallest useful capacity
    emitter.instruction("cmp rdi, rsi");                                        // is the projection smaller than that?
    emitter.instruction("cmovb rdi, rsi");                                      // capacity = max(count, 4)
    emitter.instruction("mov rsi, 7");                                          // the result stores Mixed cells
    emitter.instruction("call __rt_hash_new");                                  // rax = empty result
    emitter.instruction("mov QWORD PTR [rbp - 16], rax");                       // keep the result

    emitter.label("__rt_incomplete_view_loop");
    emitter.instruction("cmp QWORD PTR [rbp - 32], 0");                         // any entry left?
    emitter.instruction("je __rt_incomplete_view_done");                        // every entry has been copied
    emitter.instruction("sub QWORD PTR [rbp - 32], 1");                         // consume one
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // source projection
    emitter.instruction("mov rsi, QWORD PTR [rbp - 24]");                       // iterator cursor
    emitter.instruction("mov QWORD PTR [rbp - 112], rsi");                      // remember where this entry starts
    emitter.instruction("call __rt_hash_iter_next");                            // rax=cursor, rdi/rdx=key, rcx/r8=value, r9=tag
    emitter.instruction("mov QWORD PTR [rbp - 24], rax");                       // keep the next cursor
    emitter.instruction("mov QWORD PTR [rbp - 48], rdi");                       // keep the key pointer or integer
    emitter.instruction("mov QWORD PTR [rbp - 56], rdx");                       // keep the key length (-1 = integer)
    emitter.instruction("mov QWORD PTR [rbp - 72], 0");                         // no scratch key yet
    emitter.instruction("cmp rdx, -1");                                         // integer key?
    emitter.instruction("je __rt_incomplete_view_value");                       // integers keep their spelling
    emitter.instruction("test rdx, rdx");                                       // empty name?
    emitter.instruction("jz __rt_incomplete_view_bare");                        // it is not mangled
    emitter.instruction("cmp BYTE PTR [rdi], 0");                               // a mangled name starts with NUL
    emitter.instruction("jne __rt_incomplete_view_bare");                       // a public name does not
    emitter.instruction("cmp QWORD PTR [rbp - 40], 1");                         // does this view hide non-public entries?
    emitter.instruction("je __rt_incomplete_view_loop");                        // json_encode() skips them
    emitter.instruction("mov r10, 1");                                          // scan from the byte after the leading NUL
    emitter.label("__rt_incomplete_view_scan");
    emitter.instruction("cmp r10, rdx");                                        // ran past the key?
    emitter.instruction("jae __rt_incomplete_view_bare");                       // a lone leading NUL is an ordinary name
    emitter.instruction("cmp BYTE PTR [rdi + r10], 0");                         // the NUL that ends the class part?
    emitter.instruction("je __rt_incomplete_view_split");                       // yes
    emitter.instruction("add r10, 1");                                          // keep scanning
    emitter.instruction("jmp __rt_incomplete_view_scan");                       // until the separator

    emitter.label("__rt_incomplete_view_split");
    emitter.instruction("lea r11, [rdi + 1]");                                  // class part pointer
    emitter.instruction("mov QWORD PTR [rbp - 80], r11");                       // keep it
    emitter.instruction("lea r11, [r10 - 1]");                                  // class part length
    emitter.instruction("mov QWORD PTR [rbp - 88], r11");                       // keep it
    emitter.instruction("lea r11, [rdi + r10 + 1]");                            // name pointer
    emitter.instruction("mov QWORD PTR [rbp - 96], r11");                       // keep it
    emitter.instruction("mov rax, rdx");                                        // whole key length
    emitter.instruction("sub rax, r10");                                        // bytes from the separator on
    emitter.instruction("sub rax, 1");                                          // name length
    emitter.instruction("mov QWORD PTR [rbp - 104], rax");                      // keep it
    emitter.instruction("cmp QWORD PTR [rbp - 40], 0");                         // foreach keys on the bare name
    emitter.instruction("jne __rt_incomplete_view_render");                     // print_r and var_dump annotate it
    emitter.instruction("mov QWORD PTR [rbp - 48], r11");                       // bare name pointer
    emitter.instruction("mov QWORD PTR [rbp - 56], rax");                       // bare name length
    emitter.instruction("jmp __rt_incomplete_view_value");                      // copy the value under it

    // -- public names: only var_dump() adds text (its quotes) --
    emitter.label("__rt_incomplete_view_bare");
    emitter.instruction("cmp QWORD PTR [rbp - 40], 3");                         // var_dump() quotes every string key
    emitter.instruction("jne __rt_incomplete_view_value");                      // every other view keeps the name
    emitter.instruction("mov r11, QWORD PTR [rbp - 48]");                       // the public name
    emitter.instruction("mov QWORD PTR [rbp - 96], r11");                       // render it as the name part
    emitter.instruction("mov r11, QWORD PTR [rbp - 56]");                       // its length
    emitter.instruction("mov QWORD PTR [rbp - 104], r11");                      // render it as the name length
    emitter.instruction("mov QWORD PTR [rbp - 88], 0");                         // with no class part

    emitter.label("__rt_incomplete_view_render");
    emitter.instruction("mov rax, QWORD PTR [rbp - 56]");                       // mangled key length
    emitter.instruction(&format!("add rax, {KEY_PADDING}"));                    // room for quotes and the visibility word
    emitter.instruction("call __rt_heap_alloc");                                // scratch key, released after the insert
    emitter.instruction("mov QWORD PTR [rbp - 72], rax");                       // keep the scratch block
    emitter.instruction("mov rdi, rax");                                        // write cursor
    emitter.instruction("cmp QWORD PTR [rbp - 40], 3");                         // var_dump() opens a quote
    emitter.instruction("jne __rt_incomplete_view_name");                       // print_r writes the name alone
    emitter.instruction("mov BYTE PTR [rdi], 34");                              // '\"'
    emitter.instruction("add rdi, 1");                                          // past the quote
    emitter.label("__rt_incomplete_view_name");
    emitter.instruction("mov rsi, QWORD PTR [rbp - 96]");                       // name part
    emitter.instruction("mov rcx, QWORD PTR [rbp - 104]");                      // name length
    emitter.instruction("rep movsb");                                           // append the name
    emitter.instruction("cmp QWORD PTR [rbp - 40], 3");                         // var_dump() closes the quote
    emitter.instruction("jne __rt_incomplete_view_class");                      // print_r goes straight to the class
    emitter.instruction("mov BYTE PTR [rdi], 34");                              // '\"'
    emitter.instruction("add rdi, 1");                                          // past the quote
    emitter.label("__rt_incomplete_view_class");
    emitter.instruction("mov rcx, QWORD PTR [rbp - 88]");                       // class length
    emitter.instruction("test rcx, rcx");                                       // is there a class part?
    emitter.instruction("jz __rt_incomplete_view_rendered");                    // a public name carries no annotation
    emitter.instruction("mov rsi, QWORD PTR [rbp - 80]");                       // class part
    emitter.instruction("mov BYTE PTR [rdi], 58");                              // ':'
    emitter.instruction("add rdi, 1");                                          // past the separator
    emitter.instruction("cmp rcx, 1");                                          // a one-byte class part may be '*'
    emitter.instruction("jne __rt_incomplete_view_private");                    // longer parts name the declaring class
    emitter.instruction("cmp BYTE PTR [rsi], 42");                              // '*' marks a protected property
    emitter.instruction("jne __rt_incomplete_view_private");                    // a one-letter class is private
    abi::emit_symbol_address(emitter, "rsi", "_incomplete_view_protected");
    emitter.instruction("mov rcx, 9");                                          // len("protected")
    emitter.instruction("rep movsb");                                           // append the visibility
    emitter.instruction("jmp __rt_incomplete_view_rendered");                   // the key is complete
    emitter.label("__rt_incomplete_view_private");
    emitter.instruction("cmp QWORD PTR [rbp - 40], 3");                         // var_dump() quotes the class
    emitter.instruction("jne __rt_incomplete_view_class_name");                 // print_r does not
    emitter.instruction("mov BYTE PTR [rdi], 34");                              // '\"'
    emitter.instruction("add rdi, 1");                                          // past the quote
    emitter.label("__rt_incomplete_view_class_name");
    emitter.instruction("rep movsb");                                           // append the class
    emitter.instruction("cmp QWORD PTR [rbp - 40], 3");                         // var_dump() closes the quote
    emitter.instruction("jne __rt_incomplete_view_private_word");               // print_r does not
    emitter.instruction("mov BYTE PTR [rdi], 34");                              // '\"'
    emitter.instruction("add rdi, 1");                                          // past the quote
    emitter.label("__rt_incomplete_view_private_word");
    abi::emit_symbol_address(emitter, "rsi", "_incomplete_view_private");
    emitter.instruction("mov rcx, 8");                                          // len(":private")
    emitter.instruction("rep movsb");                                           // append the visibility

    emitter.label("__rt_incomplete_view_rendered");
    emitter.instruction("mov r10, QWORD PTR [rbp - 72]");                       // scratch block
    emitter.instruction("mov QWORD PTR [rbp - 48], r10");                       // it is the key
    emitter.instruction("sub rdi, r10");                                        // rendered length
    emitter.instruction("mov QWORD PTR [rbp - 56], rdi");                       // keep it

    // -- copy the value as an owned Mixed cell --
    emitter.label("__rt_incomplete_view_value");
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // source projection
    emitter.instruction("mov rsi, QWORD PTR [rbp - 112]");                      // cursor of this entry
    emitter.instruction("call __rt_hash_iter_next");                            // rcx/r8=value words, r9=tag
    emitter.instruction("call __rt_hash_entry_deref");                          // look through a reference cell
    emitter.instruction("cmp r9, 7");                                           // already a boxed Mixed cell?
    emitter.instruction("jne __rt_incomplete_view_box");                        // raw payloads are boxed here
    emitter.instruction("mov QWORD PTR [rbp - 64], rcx");                       // keep the shared cell
    emitter.instruction("mov rax, rcx");                                        // cell to retain
    emitter.instruction("call __rt_incref");                                    // the result owns one reference
    emitter.instruction("jmp __rt_incomplete_view_insert");                     // store it
    emitter.label("__rt_incomplete_view_box");
    emitter.instruction("mov rax, r9");                                         // value tag
    emitter.instruction("mov rdi, rcx");                                        // low payload word
    emitter.instruction("mov rsi, r8");                                         // high payload word
    emitter.instruction("call __rt_mixed_from_value");                          // rax = owned cell
    emitter.instruction("mov QWORD PTR [rbp - 64], rax");                       // keep the new cell

    emitter.label("__rt_incomplete_view_insert");
    emitter.instruction("mov rdi, QWORD PTR [rbp - 16]");                       // result table
    emitter.instruction("mov rsi, QWORD PTR [rbp - 48]");                       // rewritten key
    emitter.instruction("mov rdx, QWORD PTR [rbp - 56]");                       // its length
    emitter.instruction("mov rcx, QWORD PTR [rbp - 64]");                       // owned cell
    emitter.instruction("xor r8d, r8d");                                        // Mixed payloads have no high word
    emitter.instruction("mov r9, 7");                                           // value tag 7 = Mixed
    emitter.instruction("call __rt_hash_set");                                  // insert, persisting a string key
    emitter.instruction("mov QWORD PTR [rbp - 16], rax");                       // the table may have grown
    emitter.instruction("mov rax, QWORD PTR [rbp - 72]");                       // scratch key block
    emitter.instruction("test rax, rax");                                       // was one allocated?
    emitter.instruction("jz __rt_incomplete_view_loop");                        // nothing to release
    emitter.instruction("call __rt_heap_free");                                 // release the rendered key
    emitter.instruction("jmp __rt_incomplete_view_loop");                       // continue with the next entry

    emitter.label("__rt_incomplete_view_done");
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // the consumed projection
    emitter.instruction("call __rt_hash_free_deep");                            // release it
    emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                       // the rewritten projection
    emitter.instruction("mov rsp, rbp");                                        // release the rewrite frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return the owned result
}

/// Emits x86_64 `__rt_vd_incomplete_rows` (`rdi` = projection), the twin of the AArch64 walk.
fn emit_vd_rows_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: vd_incomplete_rows ---");
    emitter.label_global("__rt_vd_incomplete_rows");

    // Frame: [-8]=hash [-16]=cursor [-24]=remaining [-32]=key ptr [-40]=key len [-48]=value
    emitter.instruction("push rbp");                                            // save the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the row-walk frame
    emitter.instruction("sub rsp, 48");                                         // reserve the row-walk slots
    emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                        // keep the projection
    emitter.instruction("mov QWORD PTR [rbp - 16], 0");                         // iterator cursor = 0
    emitter.instruction("mov rax, QWORD PTR [rdi]");                            // entry count
    emitter.instruction("mov QWORD PTR [rbp - 24], rax");                       // entries left to print

    emitter.label("__rt_vd_incomplete_loop");
    emitter.instruction("cmp QWORD PTR [rbp - 24], 0");                         // any row left?
    emitter.instruction("je __rt_vd_incomplete_done");                          // every row is printed
    emitter.instruction("sub QWORD PTR [rbp - 24], 1");                         // consume one
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // projection
    emitter.instruction("mov rsi, QWORD PTR [rbp - 16]");                       // iterator cursor
    emitter.instruction("call __rt_hash_iter_next");                            // rdi/rdx=key, rcx=value
    emitter.instruction("mov QWORD PTR [rbp - 16], rax");                       // keep the next cursor
    emitter.instruction("mov QWORD PTR [rbp - 32], rdi");                       // keep the key pointer
    emitter.instruction("mov QWORD PTR [rbp - 40], rdx");                       // keep the key length
    emitter.instruction("mov QWORD PTR [rbp - 48], rcx");                       // keep the boxed value
    emitter.instruction("cmp rdx, -1");                                         // integer key?
    emitter.instruction("jne __rt_vd_incomplete_string_key");                   // names print their own quotes
    emitter.instruction("call __rt_var_dump_emit_indexed_key");                 // `[N]=>` with the integer in rdi
    emitter.instruction("jmp __rt_vd_incomplete_value");                        // print the value
    emitter.label("__rt_vd_incomplete_string_key");
    emitter.instruction("call __rt_vd_pad");                                    // indent the row
    abi::emit_symbol_address(emitter, "rsi", "_vd_str_key_open");
    emitter.instruction("mov edx, 1");                                          // only the `[`
    emitter.instruction("call __rt_vd_write");                                  // open the key
    emitter.instruction("mov rsi, QWORD PTR [rbp - 32]");                       // rendered key text
    emitter.instruction("mov rdx, QWORD PTR [rbp - 40]");                       // its length
    emitter.instruction("call __rt_vd_write");                                  // write it
    abi::emit_symbol_address(emitter, "rsi", "_vd_str_key_close");
    emitter.instruction("add rsi, 1");                                          // skip the closing quote
    emitter.instruction("mov edx, 4");                                          // `]=>` and the newline
    emitter.instruction("call __rt_vd_write");                                  // close the key

    emitter.label("__rt_vd_incomplete_value");
    emitter.instruction("mov rdi, 7");                                          // every value is a Mixed cell
    emitter.instruction("mov rsi, QWORD PTR [rbp - 48]");                       // the cell
    emitter.instruction("xor edx, edx");                                        // no high word
    emitter.instruction("call __rt_var_dump_value");                            // `TYPE(VAL)`
    emitter.instruction("jmp __rt_vd_incomplete_loop");                         // next row

    emitter.label("__rt_vd_incomplete_done");
    emitter.instruction("mov rsp, rbp");                                        // release the row-walk frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return to the var_dump caller
}

#[cfg(test)]
mod tests {
    use super::emit_incomplete_view;
    use crate::codegen_support::emit::Emitter;
    use crate::codegen_support::platform::{Arch, Platform, Target};

    /// Every target gets the key rewrite, both projection entries and the `var_dump()` rows.
    #[test]
    fn test_incomplete_view_is_emitted_for_every_target() {
        for target in [
            Target::new(Platform::MacOS, Arch::AArch64),
            Target::new(Platform::Linux, Arch::AArch64),
            Target::new(Platform::Linux, Arch::X86_64),
        ] {
            let mut emitter = Emitter::new(target);
            emit_incomplete_view(&mut emitter);
            let asm = emitter.output();
            for label in [
                "__rt_object_to_foreach_hash:",
                "__rt_object_to_public_hash:",
                "__rt_incomplete_view:",
                "__rt_vd_incomplete_rows:",
            ] {
                assert!(asm.contains(label), "{target:?} lacks {label}");
            }
            assert!(asm.contains("__rt_hash_entry_deref"), "{target:?}: {asm}");
            let marker = if target.arch == Arch::X86_64 { "cmp QWORD PTR [r10], -2" } else { "cmn x9, #2" };
            assert!(asm.contains(marker), "{target:?}: {asm}");
        }
    }
}
