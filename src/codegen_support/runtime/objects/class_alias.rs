//! Purpose:
//! Emits the run-time `class_alias()` registry: `__rt_class_alias_register` records an alias of a
//! compiled class, and `__rt_class_alias_resolve` maps a class-name string through it before the
//! by-name lookups (`__rt_new_by_name`, `__rt_class_id_by_name`, dynamic `class_exists()`).
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::managed` (emission).
//! - `crate::codegen::lower_inst::builtins::types::lower_class_alias` (register) and the by-name
//!   lookups (resolve).
//!
//! Key details:
//! - A row of `_class_aliases` is 32 bytes: alias ptr, alias len, target ptr, target len, both
//!   strings persisted (owned for the process). `_class_aliases_count` rows are live; the table
//!   holds `CLASS_ALIAS_CAPACITY` rows (Laravel's `config('app.aliases')` is ~40).
//! - `_class_static_aliases` holds the aliases the build settled, in rows of the same shape
//!   (`codegen_support::runtime::data::user`); resolve scans it after the run-time rows.
//! - Names compare case-insensitively, a leading `\` ignored, like `__rt_class_id_by_name`.
//! - Register answers php's bool: false when the original names no class (an alias of an alias
//!   resolves first) or when the alias already names a class or an alias. php also warns in both
//!   cases; the warnings are not raised.

use crate::codegen_support::{abi, emit::Emitter, platform::Arch};

/// Rows the run-time alias table holds.
pub(crate) const CLASS_ALIAS_CAPACITY: usize = 512;

/// Emits both helpers for the active target.
pub(crate) fn emit_class_alias(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => {
            emit_resolve_aarch64(emitter);
            emit_resolve_callable_aarch64(emitter);
            emit_register_aarch64(emitter);
            emit_release_aarch64(emitter);
        }
        Arch::X86_64 => {
            emit_resolve_x86_64(emitter);
            emit_resolve_callable_x86_64(emitter);
            emit_register_x86_64(emitter);
            emit_release_x86_64(emitter);
        }
    }
}

/// `__rt_class_alias_resolve`: x1/x2 = class name in, x1/x2 = resolved name out.
fn emit_resolve_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: class_alias resolve ---");
    emitter.label_global("__rt_class_alias_resolve");
    abi::emit_load_symbol_to_reg(emitter, "x9", "_class_aliases_count", 0);
    emitter.instruction("cbnz x9, __rt_car_enter");                             // aliases registered at run time
    abi::emit_load_symbol_to_reg(emitter, "x9", "_class_static_aliases_count", 0);
    emitter.instruction("cbz x9, __rt_car_ret");                                // no alias at all: the name is its own answer
    emitter.label("__rt_car_enter");
    emitter.instruction("sub sp, sp, #80");                                     // frame: query, stripped query, row, rows left, table
    emitter.instruction("stp x29, x30, [sp, #0]");                              // save frame pointer and return address
    emitter.instruction("mov x29, sp");                                         // establish the helper frame
    emitter.instruction("stp x1, x2, [sp, #16]");                               // keep the original query for a miss
    emitter.instruction("cbz x2, __rt_car_miss");                               // an empty string names no alias
    emitter.instruction("ldrb w9, [x1]");                                       // inspect an optional leading namespace separator
    emitter.instruction("cmp w9, #92");                                         // ASCII '\\'
    emitter.instruction("b.ne __rt_car_stripped");                              // nothing to strip
    emitter.instruction("add x1, x1, #1");                                      // drop the separator
    emitter.instruction("sub x2, x2, #1");                                      // and its byte from the length
    emitter.label("__rt_car_stripped");
    emitter.instruction("stp x1, x2, [sp, #32]");                               // stripped query, compared against each alias
    emitter.instruction("str xzr, [sp, #64]");                                  // table 0: the aliases registered at run time
    abi::emit_load_symbol_to_reg(emitter, "x12", "_class_aliases_count", 0);
    abi::emit_symbol_address(emitter, "x11", "_class_aliases");
    emitter.instruction("stp x11, x12, [sp, #48]");                             // first row and rows left
    emitter.label("__rt_car_loop");
    emitter.instruction("ldp x11, x12, [sp, #48]");                             // current row and rows left
    emitter.instruction("cbz x12, __rt_car_table_end");                         // every row of this table examined
    emitter.instruction("ldr x4, [x11, #8]");                                   // alias length
    emitter.instruction("ldr x2, [sp, #40]");                                   // stripped query length
    emitter.instruction("cmp x4, x2");                                          // different lengths cannot match
    emitter.instruction("b.ne __rt_car_next");                                  // try the next row
    emitter.instruction("ldr x3, [x11]");                                       // alias pointer
    emitter.instruction("ldr x1, [sp, #32]");                                   // stripped query pointer
    emitter.instruction("bl __rt_strcasecmp");                                  // case-insensitive comparison, x0 = 0 on equality
    emitter.instruction("cbnz x0, __rt_car_next");                              // a different name
    emitter.instruction("ldr x11, [sp, #48]");                                  // reload the matching row
    emitter.instruction("ldp x1, x2, [x11, #16]");                              // answer the aliased class name
    emitter.instruction("b __rt_car_done");                                     // skip the miss path
    emitter.label("__rt_car_next");
    emitter.instruction("ldp x11, x12, [sp, #48]");                             // reload the row
    emitter.instruction("add x11, x11, #32");                                   // advance to the next row
    emitter.instruction("sub x12, x12, #1");                                    // one row fewer
    emitter.instruction("stp x11, x12, [sp, #48]");                             // persist them across the comparison call
    emitter.instruction("b __rt_car_loop");                                     // continue scanning
    emitter.label("__rt_car_table_end");
    emitter.instruction("ldr x9, [sp, #64]");                                   // which table was this?
    emitter.instruction("cbnz x9, __rt_car_miss");                              // the last one: no alias of that name
    emitter.instruction("mov x9, #1");                                          // table 1: the aliases the build settled
    emitter.instruction("str x9, [sp, #64]");                                   // remember it
    abi::emit_load_symbol_to_reg(emitter, "x12", "_class_static_aliases_count", 0);
    abi::emit_symbol_address(emitter, "x11", "_class_static_aliases");
    emitter.instruction("stp x11, x12, [sp, #48]");                             // its first row and rows left
    emitter.instruction("b __rt_car_loop");                                     // scan it
    emitter.label("__rt_car_miss");
    emitter.instruction("ldp x1, x2, [sp, #16]");                               // the original name answers itself
    emitter.label("__rt_car_done");
    emitter.instruction("ldp x29, x30, [sp, #0]");                              // restore frame pointer and return address
    emitter.instruction("add sp, sp, #80");                                     // release the frame
    emitter.label("__rt_car_ret");
    emitter.instruction("ret");                                                 // resolved name in x1/x2
}

/// `__rt_class_alias_resolve_callable`: x1/x2 = callable name in, x1/x2 out. `Alias::method` answers
/// `Class::method`, built in concat scratch; any other name answers itself. Clobbers caller-saved
/// registers.
fn emit_resolve_callable_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: class_alias resolve callable ---");
    emitter.label_global("__rt_class_alias_resolve_callable");
    emitter.instruction("mov x9, #0");                                          // offset of the separator being looked for
    emitter.label("__rt_carc_scan");
    emitter.instruction("add x10, x9, #2");                                     // a separator takes two bytes
    emitter.instruction("cmp x10, x2");                                         // does one still fit in the name?
    emitter.instruction("b.hi __rt_carc_ret");                                  // a plain function name has no class part
    emitter.instruction("ldrb w11, [x1, x9]");                                  // byte at the offset
    emitter.instruction("add x9, x9, #1");                                      // the next offset
    emitter.instruction("cmp w11, #58");                                        // ASCII ':'
    emitter.instruction("b.ne __rt_carc_scan");                                 // keep looking
    emitter.instruction("ldrb w11, [x1, x9]");                                  // the byte after the colon
    emitter.instruction("cmp w11, #58");                                        // ASCII ':'
    emitter.instruction("b.ne __rt_carc_scan");                                 // a single colon separates nothing
    emitter.instruction("sub x9, x9, #1");                                      // length of the class part
    emitter.instruction("sub sp, sp, #48");                                     // frame: name, class length
    emitter.instruction("stp x29, x30, [sp, #32]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #32");                                    // establish the helper frame
    emitter.instruction("stp x1, x2, [sp]");                                    // keep the whole name
    emitter.instruction("str x9, [sp, #16]");                                   // and the length of its class part
    emitter.instruction("mov x2, x9");                                          // look the class part up alone
    abi::emit_call_label(emitter, "__rt_class_alias_resolve");
    emitter.instruction("ldp x3, x4, [sp]");                                    // the whole name again
    emitter.instruction("cmp x1, x3");                                          // a name that is no alias answers its own pointer
    emitter.instruction("b.eq __rt_carc_same");                                 // nothing to rewrite
    emitter.instruction("ldr x9, [sp, #16]");                                   // length of the class part
    emitter.instruction("add x3, x3, x9");                                      // `::method`, the rest of the name
    emitter.instruction("sub x4, x4, x9");                                      // its length
    abi::emit_call_label(emitter, "__rt_concat");
    emitter.instruction("b __rt_carc_done");                                    // x1/x2 = the rewritten name
    emitter.label("__rt_carc_same");
    emitter.instruction("mov x2, x4");                                          // the whole length, over the class part's
    emitter.label("__rt_carc_done");
    emitter.instruction("ldp x29, x30, [sp, #32]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #48");                                     // release the frame
    emitter.label("__rt_carc_ret");
    emitter.instruction("ret");                                                 // callable name in x1/x2
}

/// `__rt_class_alias_register`: x1/x2 = original, x3/x4 = alias; x0 = PHP bool.
fn emit_register_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: class_alias register ---");
    emitter.label_global("__rt_class_alias_register");
    emitter.instruction("sub sp, sp, #64");                                     // frame: original, alias, resolved original
    emitter.instruction("stp x29, x30, [sp, #0]");                              // save frame pointer and return address
    emitter.instruction("mov x29, sp");                                         // establish the helper frame
    emitter.instruction("stp x3, x4, [sp, #32]");                               // keep the alias across the lookups
    emitter.instruction("bl __rt_class_alias_resolve");                         // an alias of an alias names the first class
    emitter.instruction("stp x1, x2, [sp, #16]");                               // resolved original name
    emitter.instruction("mov x0, x1");                                          // class_id_by_name takes x0/x1
    emitter.instruction("mov x1, x2");                                          // original name length
    emitter.instruction("bl __rt_class_id_by_name");                            // does the original name a compiled class?
    emitter.instruction("cmn x0, #1");                                          // -1 is a miss
    emitter.instruction("b.eq __rt_cara_false");                                // php: Class "X" not found, false
    emitter.instruction("ldp x1, x2, [sp, #32]");                               // the alias
    emitter.instruction("bl __rt_class_alias_resolve");                         // is the alias already an alias?
    emitter.instruction("ldr x9, [sp, #32]");                                   // the alias pointer as given
    emitter.instruction("cmp x1, x9");                                          // a resolved alias answers another pointer
    emitter.instruction("b.ne __rt_cara_false");                                // the name is in use
    emitter.instruction("ldp x0, x1, [sp, #32]");                               // class_id_by_name takes x0/x1
    emitter.instruction("bl __rt_class_id_by_name");                            // does the alias name a class?
    emitter.instruction("cmn x0, #1");                                          // -1 is a free name
    emitter.instruction("b.ne __rt_cara_false");                                // php: the name is already in use, false
    abi::emit_load_symbol_to_reg(emitter, "x9", "_class_aliases_count", 0);
    emitter.instruction(&format!("cmp x9, #{}", CLASS_ALIAS_CAPACITY));         // is the alias table full?
    emitter.instruction("b.hs __rt_cara_false");                                // no row left
    emitter.instruction("ldp x1, x2, [sp, #32]");                               // persist the alias name
    emitter.instruction("bl __rt_str_persist");                                 // x1/x2 = owned alias
    emitter.instruction("stp x1, x2, [sp, #32]");                               // keep the owned alias
    emitter.instruction("ldp x1, x2, [sp, #16]");                               // persist the original name
    emitter.instruction("bl __rt_str_persist");                                 // x1/x2 = owned original
    abi::emit_load_symbol_to_reg(emitter, "x9", "_class_aliases_count", 0);
    abi::emit_symbol_address(emitter, "x10", "_class_aliases");
    emitter.instruction("add x10, x10, x9, lsl #5");                            // the first free row
    emitter.instruction("ldp x11, x12, [sp, #32]");                             // owned alias
    emitter.instruction("stp x11, x12, [x10]");                                 // row alias ptr/len
    emitter.instruction("stp x1, x2, [x10, #16]");                              // row target ptr/len
    emitter.instruction("add x9, x9, #1");                                      // one more live row
    abi::emit_symbol_address(emitter, "x10", "_class_aliases_count");
    emitter.instruction("str x9, [x10]");                                       // publish it
    emitter.instruction("mov x0, #1");                                          // PHP true
    emitter.instruction("b __rt_cara_done");                                    // skip the false path
    emitter.label("__rt_cara_false");
    emitter.instruction("mov x0, #0");                                          // PHP false
    emitter.label("__rt_cara_done");
    emitter.instruction("ldp x29, x30, [sp, #0]");                              // restore frame pointer and return address
    emitter.instruction("add sp, sp, #64");                                     // release the frame
    emitter.instruction("ret");                                                 // bool in x0
}

/// `__rt_class_alias_resolve`: rax/rdx = class name in, rax/rdx = resolved name out.
fn emit_resolve_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: class_alias resolve ---");
    emitter.label_global("__rt_class_alias_resolve");
    abi::emit_load_symbol_to_reg(emitter, "r9", "_class_aliases_count", 0);
    emitter.instruction("test r9, r9");                                         // aliases registered at run time?
    emitter.instruction("jnz __rt_car_enter_x86");                              // scan them
    abi::emit_load_symbol_to_reg(emitter, "r9", "_class_static_aliases_count", 0);
    emitter.instruction("test r9, r9");                                         // no alias at all?
    emitter.instruction("jz __rt_car_ret_x86");                                 // the name is its own answer
    emitter.label("__rt_car_enter_x86");
    emitter.instruction("push rbp");                                            // save the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("sub rsp, 64");                                         // query, stripped query, row, rows left, table
    emitter.instruction("mov QWORD PTR [rbp - 8], rax");                        // original query pointer
    emitter.instruction("mov QWORD PTR [rbp - 16], rdx");                       // original query length
    emitter.instruction("test rdx, rdx");                                       // an empty string names no alias
    emitter.instruction("jz __rt_car_miss_x86");                                // answer it unchanged
    emitter.instruction("cmp BYTE PTR [rax], 92");                              // leading namespace separator?
    emitter.instruction("jne __rt_car_stripped_x86");                           // nothing to strip
    emitter.instruction("add rax, 1");                                          // drop the separator
    emitter.instruction("sub rdx, 1");                                          // and its byte from the length
    emitter.label("__rt_car_stripped_x86");
    emitter.instruction("mov QWORD PTR [rbp - 24], rax");                       // stripped query pointer
    emitter.instruction("mov QWORD PTR [rbp - 32], rdx");                       // stripped query length
    emitter.instruction("mov QWORD PTR [rbp - 56], 0");                         // table 0: the aliases registered at run time
    abi::emit_load_symbol_to_reg(emitter, "r9", "_class_aliases_count", 0);
    abi::emit_symbol_address(emitter, "r10", "_class_aliases");
    emitter.instruction("mov QWORD PTR [rbp - 40], r10");                       // first row
    emitter.instruction("mov QWORD PTR [rbp - 48], r9");                        // rows left
    emitter.label("__rt_car_loop_x86");
    emitter.instruction("cmp QWORD PTR [rbp - 48], 0");                         // every row of this table examined?
    emitter.instruction("je __rt_car_table_end_x86");                           // go to the next table
    emitter.instruction("mov r10, QWORD PTR [rbp - 40]");                       // current row
    emitter.instruction("mov rcx, QWORD PTR [r10 + 8]");                        // alias length
    emitter.instruction("cmp rcx, QWORD PTR [rbp - 32]");                       // different lengths cannot match
    emitter.instruction("jne __rt_car_next_x86");                               // try the next row
    emitter.instruction("mov rdi, QWORD PTR [rbp - 24]");                       // stripped query pointer
    emitter.instruction("mov rsi, QWORD PTR [rbp - 32]");                       // stripped query length
    emitter.instruction("mov rdx, QWORD PTR [r10]");                            // alias pointer
    emitter.instruction("call __rt_strcasecmp");                                // rax = 0 on equality
    emitter.instruction("test rax, rax");                                       // the same name?
    emitter.instruction("jnz __rt_car_next_x86");                               // a different name
    emitter.instruction("mov r10, QWORD PTR [rbp - 40]");                       // reload the matching row
    emitter.instruction("mov rax, QWORD PTR [r10 + 16]");                       // aliased class name pointer
    emitter.instruction("mov rdx, QWORD PTR [r10 + 24]");                       // aliased class name length
    emitter.instruction("jmp __rt_car_done_x86");                               // skip the miss path
    emitter.label("__rt_car_next_x86");
    emitter.instruction("add QWORD PTR [rbp - 40], 32");                        // advance to the next row
    emitter.instruction("sub QWORD PTR [rbp - 48], 1");                         // one row fewer
    emitter.instruction("jmp __rt_car_loop_x86");                               // continue scanning
    emitter.label("__rt_car_table_end_x86");
    emitter.instruction("cmp QWORD PTR [rbp - 56], 0");                         // which table was this?
    emitter.instruction("jne __rt_car_miss_x86");                               // the last one: no alias of that name
    emitter.instruction("mov QWORD PTR [rbp - 56], 1");                         // table 1: the aliases the build settled
    abi::emit_load_symbol_to_reg(emitter, "r9", "_class_static_aliases_count", 0);
    abi::emit_symbol_address(emitter, "r10", "_class_static_aliases");
    emitter.instruction("mov QWORD PTR [rbp - 40], r10");                       // its first row
    emitter.instruction("mov QWORD PTR [rbp - 48], r9");                        // its rows left
    emitter.instruction("jmp __rt_car_loop_x86");                               // scan it
    emitter.label("__rt_car_miss_x86");
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // the original name answers itself
    emitter.instruction("mov rdx, QWORD PTR [rbp - 16]");                       // with its original length
    emitter.label("__rt_car_done_x86");
    emitter.instruction("add rsp, 64");                                         // release the frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.label("__rt_car_ret_x86");
    emitter.instruction("ret");                                                 // resolved name in rax/rdx
}

/// `__rt_class_alias_resolve_callable`: rax/rdx = callable name in, rax/rdx out; see the ARM64 twin.
fn emit_resolve_callable_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: class_alias resolve callable ---");
    emitter.label_global("__rt_class_alias_resolve_callable");
    emitter.instruction("xor r9d, r9d");                                        // offset of the separator being looked for
    emitter.label("__rt_carc_scan_x86");
    emitter.instruction("lea r10, [r9 + 2]");                                   // a separator takes two bytes
    emitter.instruction("cmp r10, rdx");                                        // does one still fit in the name?
    emitter.instruction("ja __rt_carc_ret_x86");                                // a plain function name has no class part
    emitter.instruction("add r9, 1");                                           // the next offset
    emitter.instruction("cmp BYTE PTR [rax + r9 - 1], 58");                     // ASCII ':' at the offset
    emitter.instruction("jne __rt_carc_scan_x86");                              // keep looking
    emitter.instruction("cmp BYTE PTR [rax + r9], 58");                         // ASCII ':' after it
    emitter.instruction("jne __rt_carc_scan_x86");                              // a single colon separates nothing
    emitter.instruction("sub r9, 1");                                           // length of the class part
    emitter.instruction("push rbp");                                            // save the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("sub rsp, 32");                                         // name, class length
    emitter.instruction("mov QWORD PTR [rbp - 8], rax");                        // keep the whole name
    emitter.instruction("mov QWORD PTR [rbp - 16], rdx");                       // and its length
    emitter.instruction("mov QWORD PTR [rbp - 24], r9");                        // and the length of its class part
    emitter.instruction("mov rdx, r9");                                         // look the class part up alone
    abi::emit_call_label(emitter, "__rt_class_alias_resolve");
    emitter.instruction("cmp rax, QWORD PTR [rbp - 8]");                        // a name that is no alias answers its own pointer
    emitter.instruction("je __rt_carc_same_x86");                               // nothing to rewrite
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // the whole name
    emitter.instruction("mov rsi, QWORD PTR [rbp - 16]");                       // its length
    emitter.instruction("add rdi, QWORD PTR [rbp - 24]");                       // `::method`, the rest of the name
    emitter.instruction("sub rsi, QWORD PTR [rbp - 24]");                       // its length
    abi::emit_call_label(emitter, "__rt_concat");
    emitter.instruction("jmp __rt_carc_done_x86");                              // rax/rdx = the rewritten name
    emitter.label("__rt_carc_same_x86");
    emitter.instruction("mov rdx, QWORD PTR [rbp - 16]");                       // the whole length, over the class part's
    emitter.label("__rt_carc_done_x86");
    emitter.instruction("add rsp, 32");                                         // release the frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.label("__rt_carc_ret_x86");
    emitter.instruction("ret");                                                 // callable name in rax/rdx
}

/// `__rt_class_alias_register`: rdi/rsi = original, rdx/rcx = alias; rax = PHP bool.
fn emit_register_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: class_alias register ---");
    emitter.label_global("__rt_class_alias_register");
    emitter.instruction("push rbp");                                            // save the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("sub rsp, 48");                                         // original, alias, owned alias
    emitter.instruction("mov QWORD PTR [rbp - 24], rdx");                       // alias pointer
    emitter.instruction("mov QWORD PTR [rbp - 32], rcx");                       // alias length
    emitter.instruction("mov rax, rdi");                                        // resolve takes rax/rdx
    emitter.instruction("mov rdx, rsi");                                        // original length
    emitter.instruction("call __rt_class_alias_resolve");                       // an alias of an alias names the first class
    emitter.instruction("mov QWORD PTR [rbp - 8], rax");                        // resolved original pointer
    emitter.instruction("mov QWORD PTR [rbp - 16], rdx");                       // resolved original length
    emitter.instruction("mov rdi, rax");                                        // class_id_by_name takes rdi/rsi
    emitter.instruction("mov rsi, rdx");                                        // original length
    emitter.instruction("call __rt_class_id_by_name");                          // does the original name a compiled class?
    emitter.instruction("cmp rax, -1");                                         // -1 is a miss
    emitter.instruction("je __rt_cara_false_x86");                              // php: Class "X" not found, false
    emitter.instruction("mov rax, QWORD PTR [rbp - 24]");                       // the alias
    emitter.instruction("mov rdx, QWORD PTR [rbp - 32]");                       // its length
    emitter.instruction("call __rt_class_alias_resolve");                       // is the alias already an alias?
    emitter.instruction("cmp rax, QWORD PTR [rbp - 24]");                       // a resolved alias answers another pointer
    emitter.instruction("jne __rt_cara_false_x86");                             // the name is in use
    emitter.instruction("mov rdi, QWORD PTR [rbp - 24]");                       // class_id_by_name takes rdi/rsi
    emitter.instruction("mov rsi, QWORD PTR [rbp - 32]");                       // alias length
    emitter.instruction("call __rt_class_id_by_name");                          // does the alias name a class?
    emitter.instruction("cmp rax, -1");                                         // -1 is a free name
    emitter.instruction("jne __rt_cara_false_x86");                             // php: the name is already in use, false
    abi::emit_load_symbol_to_reg(emitter, "r9", "_class_aliases_count", 0);
    emitter.instruction(&format!("cmp r9, {}", CLASS_ALIAS_CAPACITY));          // is the alias table full?
    emitter.instruction("jae __rt_cara_false_x86");                             // no row left
    emitter.instruction("mov rax, QWORD PTR [rbp - 24]");                       // persist the alias name
    emitter.instruction("mov rdx, QWORD PTR [rbp - 32]");                       // alias length
    emitter.instruction("call __rt_str_persist");                               // rax/rdx = owned alias
    emitter.instruction("mov QWORD PTR [rbp - 24], rax");                       // keep the owned alias
    emitter.instruction("mov QWORD PTR [rbp - 32], rdx");                       // and its length
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // persist the original name
    emitter.instruction("mov rdx, QWORD PTR [rbp - 16]");                       // original length
    emitter.instruction("call __rt_str_persist");                               // rax/rdx = owned original
    abi::emit_load_symbol_to_reg(emitter, "r9", "_class_aliases_count", 0);
    abi::emit_symbol_address(emitter, "r10", "_class_aliases");
    emitter.instruction("mov r11, r9");                                         // the first free row index
    emitter.instruction("shl r11, 5");                                          // index * 32
    emitter.instruction("add r10, r11");                                        // row address
    emitter.instruction("mov r11, QWORD PTR [rbp - 24]");                       // owned alias pointer
    emitter.instruction("mov QWORD PTR [r10], r11");                            // row alias ptr
    emitter.instruction("mov r11, QWORD PTR [rbp - 32]");                       // owned alias length
    emitter.instruction("mov QWORD PTR [r10 + 8], r11");                        // row alias len
    emitter.instruction("mov QWORD PTR [r10 + 16], rax");                       // row target ptr
    emitter.instruction("mov QWORD PTR [r10 + 24], rdx");                       // row target len
    emitter.instruction("add r9, 1");                                           // one more live row
    abi::emit_symbol_address(emitter, "r10", "_class_aliases_count");
    emitter.instruction("mov QWORD PTR [r10], r9");                             // publish it
    emitter.instruction("mov eax, 1");                                          // PHP true
    emitter.instruction("jmp __rt_cara_done_x86");                              // skip the false path
    emitter.label("__rt_cara_false_x86");
    emitter.instruction("xor eax, eax");                                        // PHP false
    emitter.label("__rt_cara_done_x86");
    emitter.instruction("add rsp, 48");                                         // release the frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // bool in rax
}

/// `__rt_class_alias_release`: frees every row's persisted names and empties the table (the
/// main epilogue calls it before the heap-debug report).
fn emit_release_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: class_alias release ---");
    emitter.label_global("__rt_class_alias_release");
    emitter.instruction("sub sp, sp, #32");                                     // frame: row index
    emitter.instruction("stp x29, x30, [sp, #0]");                              // save frame pointer and return address
    emitter.instruction("mov x29, sp");                                         // establish the helper frame
    emitter.instruction("str xzr, [sp, #16]");                                  // row index 0
    emitter.label("__rt_carl_loop");
    emitter.instruction("ldr x11, [sp, #16]");                                  // current row index
    abi::emit_load_symbol_to_reg(emitter, "x9", "_class_aliases_count", 0);
    emitter.instruction("cmp x11, x9");                                         // every live row freed?
    emitter.instruction("b.ge __rt_carl_done");                                 // the table is empty
    abi::emit_symbol_address(emitter, "x10", "_class_aliases");
    emitter.instruction("add x10, x10, x11, lsl #5");                           // row = table + index * 32
    emitter.instruction("str x10, [sp, #24]");                                  // keep the row across the first free
    emitter.instruction("ldr x0, [x10]");                                       // owned alias name
    emitter.instruction("bl __rt_heap_free_safe");                              // release it
    emitter.instruction("ldr x10, [sp, #24]");                                  // reload the row
    emitter.instruction("ldr x0, [x10, #16]");                                  // owned target name
    emitter.instruction("bl __rt_heap_free_safe");                              // release it
    emitter.instruction("ldr x11, [sp, #16]");                                  // reload the row index
    emitter.instruction("add x11, x11, #1");                                    // advance to the next row
    emitter.instruction("str x11, [sp, #16]");                                  // persist it across the frees
    emitter.instruction("b __rt_carl_loop");                                    // continue
    emitter.label("__rt_carl_done");
    abi::emit_symbol_address(emitter, "x10", "_class_aliases_count");
    emitter.instruction("str xzr, [x10]");                                      // no alias is left
    emitter.instruction("ldp x29, x30, [sp, #0]");                              // restore frame pointer and return address
    emitter.instruction("add sp, sp, #32");                                     // release the frame
    emitter.instruction("ret");                                                 // done
}

/// `__rt_class_alias_release` on x86_64.
fn emit_release_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: class_alias release ---");
    emitter.label_global("__rt_class_alias_release");
    emitter.instruction("push rbp");                                            // save the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("sub rsp, 16");                                         // row index, row address
    emitter.instruction("mov QWORD PTR [rbp - 8], 0");                          // row index 0
    emitter.label("__rt_carl_loop_x86");
    emitter.instruction("mov r11, QWORD PTR [rbp - 8]");                        // current row index
    abi::emit_load_symbol_to_reg(emitter, "r9", "_class_aliases_count", 0);
    emitter.instruction("cmp r11, r9");                                         // every live row freed?
    emitter.instruction("jge __rt_carl_done_x86");                              // the table is empty
    abi::emit_symbol_address(emitter, "r10", "_class_aliases");
    emitter.instruction("shl r11, 5");                                          // index * 32
    emitter.instruction("add r10, r11");                                        // row address
    emitter.instruction("mov QWORD PTR [rbp - 16], r10");                       // keep the row across the first free
    emitter.instruction("mov rax, QWORD PTR [r10]");                            // owned alias name
    emitter.instruction("call __rt_heap_free_safe");                            // release it
    emitter.instruction("mov r10, QWORD PTR [rbp - 16]");                       // reload the row
    emitter.instruction("mov rax, QWORD PTR [r10 + 16]");                       // owned target name
    emitter.instruction("call __rt_heap_free_safe");                            // release it
    emitter.instruction("add QWORD PTR [rbp - 8], 1");                          // advance to the next row
    emitter.instruction("jmp __rt_carl_loop_x86");                              // continue
    emitter.label("__rt_carl_done_x86");
    abi::emit_symbol_address(emitter, "r10", "_class_aliases_count");
    emitter.instruction("mov QWORD PTR [r10], 0");                              // no alias is left
    emitter.instruction("add rsp, 16");                                         // release the frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// `Alias::method` has its class part resolved, then the rest of the name put back behind it, on
    /// every target.
    #[test]
    fn a_callable_name_resolves_its_class_part() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let target = Target::parse(name).unwrap();
            let mut emitter = Emitter::new(target);
            match target.arch {
                Arch::AArch64 => emit_resolve_callable_aarch64(&mut emitter),
                Arch::X86_64 => emit_resolve_callable_x86_64(&mut emitter),
            }
            let assembly = emitter.output();
            let separator = assembly.find("58").unwrap();
            let resolve = assembly.find("__rt_class_alias_resolve\n").or_else(|| assembly.rfind("__rt_class_alias_resolve ")).unwrap();
            let concat = assembly.find("__rt_concat").unwrap();
            assert!(separator < resolve && resolve < concat, "{name}:\n{assembly}");
        }
    }
}
