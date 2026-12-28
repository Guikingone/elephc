//! Purpose:
//! Emits the `__rt_wordwrap` runtime helper implementing PHP's word-aware wordwrap, once for
//! both architectures through the portable macro assembler.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::strings`.
//!
//! Key details:
//! - Follows php-src's `wordwrap()`: a line breaks at the last space at/after the wrap width; an
//!   over-long word is left intact unless `cut_long_words` is set. An existing occurrence of the
//!   break string itself, not `\n`, starts a new line. Like php, a break string that ends the
//!   text is only recognized on the path php takes for a one-byte break without cutting.
//! - Every step inserts at most one break per source byte, so the `textlen * (1 + break_len)`
//!   worst case is reserved through `__rt_concat_reserve` before the first store; long inputs
//!   fall back to heap storage instead of running off the end of the concat scratch buffer.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;
use crate::codegen_support::runtime::portable::{Asm, Cond};
use crate::codegen_support::abi;

const TEXT: usize = 8;
const TEXT_LEN: usize = 16;
const WIDTH: usize = 24;
const BREAK: usize = 32;
const BREAK_LEN: usize = 40;
const CUT: usize = 48;
const DEST: usize = 56;
const DEST_LEN: usize = 64;
/// Index after which an existing break string is no longer recognized.
const BREAK_LIMIT: usize = 72;
const CURRENT: usize = 80;
const LINE_START: usize = 88;
const LAST_SPACE: usize = 96;
const FRAME: usize = 112;

/// Emits `__rt_wordwrap` for the active target.
///
/// Input: `x1`/`x2` source, `x3` width, `x4`/`x5` break string, `x6` cut flag (AArch64);
/// `rax`/`rdx`, `rdi`, `rcx`/`r8`, `r9` (x86_64). The break string is not empty.
/// Output: `x1`/`x2` or `rax`/`rdx` = result pointer and length, published in the concat scratch
/// or owned by the heap. Clobbers every caller-saved register; a wrapped size bound reports
/// PHP's allocation-overflow fatal.
pub fn emit_wordwrap(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: wordwrap (word-aware) ---");
    emitter.label_global("__rt_wordwrap");
    abi::emit_frame_prologue(emitter, FRAME);
    let inputs = match emitter.target.arch {
        Arch::AArch64 => ["x1", "x2", "x3", "x4", "x5", "x6"],
        Arch::X86_64 => ["rax", "rdx", "rdi", "rcx", "r8", "r9"],
    };
    let mut a = Asm::new(emitter, "__rt_wordwrap");
    let [t0, t1, t2, t3, t4, t5] = a.t;
    let ret = a.ret;
    let [text, text_len] = a.text;
    for (register, slot) in inputs.into_iter().zip([TEXT, TEXT_LEN, WIDTH, BREAK, BREAK_LEN, CUT]) {
        a.store(register, slot);
    }

    a.note("-- reserve one break string per source byte before writing anything --");
    match a.e.target.arch {
        Arch::AArch64 => {
            a.e.instruction("add x9, x5, #1");                                  // one source byte and the break inserted after it
            a.e.instruction("umulh x10, x2, x9");                               // high half of textlen * (1 + break length)
            a.e.instruction("cbnz x10, __rt_wordwrap_overflow");                // reject a wrapped size
            a.e.instruction("mul x0, x2, x9");                                  // worst-case result size
        }
        Arch::X86_64 => {
            a.e.instruction("lea rax, [r8 + 1]");                               // one source byte and the break inserted after it
            a.e.instruction("imul rax, rdx");                                   // worst-case result size
            a.e.instruction("jo __rt_wordwrap_overflow");                       // reject a wrapped size
        }
    }
    a.call("__rt_concat_reserve");
    a.store(ret, DEST);
    a.li(t0, 0);
    for slot in [DEST_LEN, CURRENT, LINE_START, LAST_SPACE] {
        a.store(t0, slot);
    }

    a.note("-- a trailing break string counts only for a one-byte break without cutting --");
    a.load(t0, TEXT_LEN);
    a.load(t1, BREAK_LEN);
    a.load(t2, CUT);
    a.bri(Cond::Ne, t1, 1, "strict_limit");
    a.bri(Cond::Eq, t2, 0, "limit");
    a.label("strict_limit");
    a.sub(t0, t1);
    a.label("limit");
    a.store(t0, BREAK_LIMIT);

    a.label("loop");
    a.load(t0, TEXT);
    a.load(t1, CURRENT);
    a.load(t2, TEXT_LEN);
    a.br(Cond::Ge, t1, t2, "tail");
    a.load(t2, BREAK_LIMIT);
    a.br(Cond::Ge, t1, t2, "not_break");

    a.note("-- does the break string start here? --");
    a.load(t2, BREAK);
    a.li(t3, 0);
    a.label("compare");
    a.ldrb(t4, t0, t1);
    a.ldrb(t5, t2, t3);
    a.br(Cond::Ne, t4, t5, "not_break");
    a.addi(t1, 1);
    a.addi(t3, 1);
    a.load(t4, BREAK_LEN);
    a.br(Cond::Lo, t3, t4, "compare");
    a.note("-- yes: copy the line with its break and start the next one --");
    a.store(t1, CURRENT);
    copy_line(&mut a, CURRENT);
    a.load(t1, CURRENT);
    a.store(t1, LINE_START);
    a.store(t1, LAST_SPACE);
    a.jmp("loop");

    a.label("not_break");
    a.load(t1, CURRENT);
    a.ldrb(t4, t0, t1);
    a.mov(t2, t1);
    a.load(t3, LINE_START);
    a.sub(t2, t3);
    a.load(t5, WIDTH);
    a.bri(Cond::Ne, t4, 32, "word");

    a.note("-- a space at or past the width becomes the break --");
    a.br(Cond::Lt, t2, t5, "remember_space");
    copy_line(&mut a, CURRENT);
    copy_break(&mut a);
    a.load(t1, CURRENT);
    a.addi(t1, 1);
    a.store(t1, LINE_START);
    a.label("remember_space");
    a.load(t1, CURRENT);
    a.store(t1, LAST_SPACE);
    a.jmp("next");

    a.note("-- a word past the width goes to the next line, or is cut when it fills this one --");
    a.label("word");
    a.br(Cond::Lt, t2, t5, "next");
    a.load(t4, LAST_SPACE);
    a.br(Cond::Lt, t3, t4, "at_space");
    a.load(t4, CUT);
    a.bri(Cond::Eq, t4, 0, "next");
    copy_line(&mut a, CURRENT);
    copy_break(&mut a);
    a.load(t1, CURRENT);
    a.store(t1, LINE_START);
    a.store(t1, LAST_SPACE);
    a.jmp("next");
    a.label("at_space");
    copy_line(&mut a, LAST_SPACE);
    copy_break(&mut a);
    a.load(t1, LAST_SPACE);
    a.addi(t1, 1);
    a.store(t1, LINE_START);
    a.store(t1, LAST_SPACE);
    a.label("next");
    a.load(t1, CURRENT);
    a.addi(t1, 1);
    a.store(t1, CURRENT);
    a.jmp("loop");

    a.label("tail");
    copy_line(&mut a, TEXT_LEN);
    a.load(text, DEST);
    a.load(text_len, DEST_LEN);
    a.call("__rt_concat_publish");
    abi::emit_frame_restore(a.e, FRAME);
    abi::emit_return(a.e);
    a.label("overflow");
    abi::emit_jump(a.e, "__rt_alloc_overflow");
}

/// Appends the source bytes from the line start up to the index held in the `end` slot.
/// Clobbers every temporary.
fn copy_line(a: &mut Asm<'_>, end: usize) {
    let [source, start, dest, len, count, index] = a.t;
    a.load(source, TEXT);
    a.load(start, LINE_START);
    a.load(count, end);
    a.sub(count, start);
    a.add(source, start);
    a.load(dest, DEST);
    a.load(len, DEST_LEN);
    a.append_bytes(dest, len, source, count, [index, start]);
    a.store(len, DEST_LEN);
}

/// Appends the break string. Clobbers every temporary.
fn copy_break(a: &mut Asm<'_>) {
    let [source, byte, dest, len, count, index] = a.t;
    a.load(source, BREAK);
    a.load(count, BREAK_LEN);
    a.load(dest, DEST);
    a.load(len, DEST_LEN);
    a.append_bytes(dest, len, source, count, [index, byte]);
    a.store(len, DEST_LEN);
}
