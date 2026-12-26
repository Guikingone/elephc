//! Purpose:
//! Emits the runtime step that gives an `(array)` cast php's shape for a class whose storage is
//! elephc's own: `(array) $date` lists `date`, `timezone_type` and `timezone`, not the backing
//! slots.
//!
//! Called from:
//! - `__rt_object_to_array` and `__rt_object_to_hash`, the two object-to-array walks, in their
//!   cast mode.
//!
//! Key details:
//! - `_class_cast_projection_ptrs[class_id]` holds the class's `__elephc_cast($raw)` method, or
//!   0. The method takes the walked properties and returns the array php shows.
//! - The step consumes the walked hash and returns an owned one, so a class without a projection
//!   costs one table read.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::runtime::portable::{Asm, Cond};

// Frame slots, in bytes below the frame pointer.
const OBJECT: usize = 8;
const HASH: usize = 16;
const RAW_BOX: usize = 24;
const RESULT_BOX: usize = 32;
const FRAME: usize = 64;

/// Runtime value tag of an indexed array.
const TAG_ARRAY: i64 = 4;
/// Runtime value tag of a hash.
const TAG_HASH: i64 = 5;

/// Emits `__rt_object_cast_projection(object, owned hash) -> owned hash` in C argument registers.
pub(crate) fn emit_object_cast_projection(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: object_cast_projection ---");
    emitter.label_global("__rt_object_cast_projection");
    abi::emit_frame_prologue(emitter, FRAME);
    let mut a = Asm::new(emitter, "__rt_object_cast_projection");
    let [class, table, ..] = a.t;
    let ret = a.ret;
    let (object, hash) = (a.arg(0), a.arg(1));
    a.store(object, OBJECT);
    a.store(hash, HASH);

    a.note("find the class's projection; a class without one keeps the walked hash");
    a.bri(Cond::Eq, object, 0, "keep");
    a.load_word(class, object, 0);
    a.symbol(table, "_class_gc_desc_count");
    a.load_word(table, table, 0);
    a.br(Cond::Hs, class, table, "keep");
    a.symbol(table, "_class_cast_projection_ptrs");
    a.shl(class, 3);
    a.add(table, class);
    a.load_word(table, table, 0);
    a.bri(Cond::Eq, table, 0, "keep");

    a.note("box the walked hash as the method's argument, which then holds its only reference");
    let [tag, low, high] = a.boxed;
    a.load(low, HASH);
    a.li(tag, TAG_HASH);
    a.li(high, 0);
    a.call("__rt_mixed_from_value");
    a.store(ret, RAW_BOX);
    a.load(ret, HASH);
    a.call("__rt_decref_any");

    a.note("call the method and take its array out of the returned box");
    let [class, table, ..] = a.t;
    a.load(class, OBJECT);
    a.load_word(class, class, 0);
    a.shl(class, 3);
    a.symbol(table, "_class_cast_projection_ptrs");
    a.add(table, class);
    a.load_word(table, table, 0);
    let (object, raw) = (a.arg(0), a.arg(1));
    a.load(object, OBJECT);
    a.load(raw, RAW_BOX);
    abi::emit_call_reg(a.e, table);
    a.store(ret, RESULT_BOX);
    a.load(ret, RAW_BOX);
    a.call("__rt_decref_any");
    a.load(ret, RESULT_BOX);
    a.call("__rt_mixed_unbox");
    let [tag, low, _] = a.unboxed;
    let kind = a.t[0];
    a.store(low, HASH);
    a.mov(kind, tag);
    a.bri(Cond::Eq, kind, TAG_ARRAY, "indexed");
    a.mov(ret, low);
    a.call("__rt_incref");
    a.jmp("release");
    a.label("indexed");
    let list = a.arg(0);
    a.load(list, HASH);
    a.call("__rt_array_to_hash");
    a.store(ret, HASH);
    a.label("release");
    a.load(ret, RESULT_BOX);
    a.call("__rt_decref_any");

    a.label("keep");
    a.load(ret, HASH);
    abi::emit_frame_restore(a.e, FRAME);
    abi::emit_return(a.e);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// Verifies both architectures emit the step with its table read and its method call.
    #[test]
    fn cast_projection_is_emitted_on_both_architectures() {
        for (name, call) in [("macos-aarch64", "blr "), ("linux-aarch64", "blr "), ("linux-x86_64", "call r")] {
            let mut emitter = Emitter::new(Target::parse(name).expect("supported target"));
            emit_object_cast_projection(&mut emitter);
            let assembly = emitter.output();
            for text in ["__rt_object_cast_projection:", "_class_cast_projection_ptrs", "__rt_mixed_unbox", call] {
                assert!(assembly.contains(text), "{name}: {text}");
            }
        }
    }
}
