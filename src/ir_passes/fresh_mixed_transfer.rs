//! Purpose:
//! Transfers owned Mixed boxes into assignment copies without allocating
//! a second Mixed cell or releasing the transferred owner.
//!
//! Called from:
//! - `driver::optimize_module()` after the ordinary optimization fixed point.
//!
//! Key details:
//! - Checked integer and dynamic numeric add/sub/mul return independent numeric cells, so their
//!   copy is dropped statically.
//! - Any other owned temporary whose clone is immediately followed by its release becomes a
//!   take (`MixedClone` carrying `Bool(true)`): the runtime moves the box when it is uniquely
//!   owned and not a reference wrapper, and otherwise clones and releases as before. An acquired
//!   source is shared by construction and keeps its copy.
//! - The source must be used only by the clone and its adjacent release.
//! - No integer-sink specialization runs after this ownership-only rewrite.

use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};

use crate::ir::{DataPool, Function, Immediate, IrHeapKind, IrType, MixedNumericOp, Op, Ownership, ValueDef};

use super::driver::IrPass;
use super::rewrite::{count_value_uses, neutralize_to_nop, replace_all_uses};

/// Removes redundant copies of owned Mixed cells that die at the copy.
pub struct FreshMixedTransfer;

impl IrPass for FreshMixedTransfer {
    /// Names this ownership finalization pass for validation diagnostics.
    fn name(&self) -> &'static str {
        "fresh-mixed-transfer"
    }

    /// Keeps ownership transfer separate from checked integer sink discovery.
    fn run_after_fixed_point(&self) -> bool {
        true
    }

    /// Avoids use counting when the function has no assignment clone.
    fn is_applicable(&self, function: &Function) -> bool {
        function.instructions.iter().any(|inst| inst.op == Op::MixedClone)
    }

    /// Replaces the copied owner only when the original cannot escape or survive.
    fn run(&self, function: &mut Function, _data: &mut DataPool) -> bool {
        let uses = count_value_uses(function);
        let mut replacements = HashMap::default();
        let mut removed = Vec::new();
        let mut takes = Vec::new();

        for block in &function.blocks {
            let mut preceding = HashSet::default();
            for (position, &clone_id) in block.instructions.iter().enumerate() {
                preceding.insert(clone_id);
                let clone = &function.instructions[clone_id.as_raw() as usize];
                if clone.op != Op::MixedClone || clone.operands.len() != 1
                    || clone.immediate.is_some()
                {
                    continue;
                }
                let source = clone.operands[0];
                let Some(result) = clone.result else { continue };
                let Some(source_value) = function.value(source) else { continue };
                let Some(result_value) = function.value(result) else { continue };
                if source_value.ownership != Ownership::Owned
                    || result_value.ownership != Ownership::Owned
                    || source_value.ir_type != IrType::Heap(IrHeapKind::Mixed)
                    || source_value.ir_type != result_value.ir_type
                    || uses.get(&source) != Some(&2)
                {
                    continue;
                }
                let ValueDef::Instruction { inst: producer_id, .. } = source_value.def else {
                    continue;
                };
                let producer = &function.instructions[producer_id.as_raw() as usize];
                let fresh_numeric = matches!(producer.op, Op::ICheckedAdd | Op::ICheckedSub | Op::ICheckedMul)
                    || (producer.op == Op::MixedNumericBinop && matches!(producer.immediate,
                        Some(Immediate::MixedNumericOp(MixedNumericOp::Add | MixedNumericOp::Sub | MixedNumericOp::Mul))));
                if !preceding.contains(&producer_id) {
                    continue;
                }
                let next = block.instructions[position + 1..].iter().copied().find(|id| {
                    function.instructions[id.as_raw() as usize].op != Op::Nop
                });
                let Some(release_id) = next else { continue };
                let release = &function.instructions[release_id.as_raw() as usize];
                if release.op != Op::Release || release.operands != [source]
                    || release.immediate.is_some()
                {
                    continue;
                }
                if fresh_numeric {
                    replacements.insert(result, source);
                    removed.extend([clone_id, release_id]);
                } else if !may_live_in_a_frame_cell(producer.op) && producer.op != Op::Acquire {
                    takes.push(clone_id);
                    removed.push(release_id);
                }
            }
        }

        if removed.is_empty() {
            return false;
        }
        for id in takes {
            function.instructions[id.as_raw() as usize].immediate = Some(Immediate::Bool(true));
        }
        replace_all_uses(function, &replacements);
        for id in removed {
            neutralize_to_nop(&mut function.instructions[id.as_raw() as usize]);
        }
        true
    }
}

/// Producers whose result the numeric stack allocator may keep in a frame cell, where a take
/// would have no heap owner to move.
fn may_live_in_a_frame_cell(op: Op) -> bool {
    matches!(op, Op::ICheckedAdd | Op::ICheckedSub | Op::ICheckedMul | Op::ICheckedPow | Op::ICheckedDiv
        | Op::MixedNumericBinop | Op::MixedMinMax | Op::MixedAddInt | Op::MixedSubInt)
}
