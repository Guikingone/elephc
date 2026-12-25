//! Purpose:
//! Runs a loop-invariant `count(json_decode($s, true))` probe once instead of per iteration.
//!
//! Called from:
//! - The EIR fixed-point driver after the JSON count sink and loop scalarization.
//!
//! Key details:
//! - The result is cached in a hidden slot, filled by the first iteration that reaches the
//!   decode. Every per-iteration guard before it (php's null deprecation, the `TypeError` for an
//!   array) stays where it is, so it keeps its order and its diagnostics.
//! - The source must be a stable PHP local that is neither written nor address-escaping in the
//!   loop. The loop must execute at least once (an `argc + positive constant` runtime bound or a
//!   positive constant bound).
//! - A loop holding any instruction outside `runs_no_php_code` is left alone: user code or
//!   another JSON call could change the source or observe the JSON error state.
//! - Exception handlers, generators, fibers, dynamic eval and nested loops reject the rewrite.

use crate::fast_hash::{FastMap as HashMap};

use crate::ir::{
    BasicBlock, BlockId, CmpPredicate, DataPool, Function, Immediate, InstId, Instruction, IrType, LocalKind,
    LocalSlotId, Op, Ownership, PassOrigin, RuntimeCallTarget, RuntimeFnId, Terminator, ValueDef,
    ValueId,
};
use crate::types::PhpType;

use super::by_ref_alias::address_escaping_slots;
use super::cfg::has_exception_handlers;
use super::dominance::compute_dominance;
use super::driver::IrPass;
use super::integer_range::main_argc_slot;
use super::loops::{compute_loops, NaturalLoop};
use super::rewrite::{defining_instruction, replace_all_uses};

/// Hoists loop-invariant count-only JSON decodes into their preheader.
pub struct JsonDecodeCountHoist;

impl IrPass for JsonDecodeCountHoist {
    /// Names the pass in fixed-point validation errors.
    fn name(&self) -> &'static str {
        "json_decode_count_hoist"
    }

    /// Hoists every loop whose count-only decode is provably loop-invariant.
    fn run(&self, function: &mut Function, _data: &mut DataPool) -> bool {
        if has_exception_handlers(function)
            || function.flags.is_generator
            || function.flags.is_fiber_wrapper
            || super::local_scope::has_dynamic_eval(function)
            || function.instructions.iter().any(|inst| {
                inst.op == Op::RuntimeCall && matches!(inst.immediate, Some(Immediate::Data(_)))
            })
        {
            return false;
        }
        let escaping = address_escaping_slots(function);
        // A function without a cycle has no loop: skip the dominance and loop analyses.
        if !super::cfg::may_have_cycle(function) {
            return false;
        }
        let dominance = compute_dominance(function);
        let loops = compute_loops(function, &dominance);
        if loops.is_empty() {
            return false;
        }
        let mut changed = false;
        for loop_ref in loops.loops() {
            if loop_ref.parent.is_some() {
                continue;
            }
            let Some(plan) = plan_loop(function, loop_ref, &escaping, &dominance) else {
                continue;
            };
            if apply(function, plan) {
                changed = true;
            }
        }
        changed
    }
}

/// The proven run-once rewrite for one loop.
struct Plan {
    preheader: BlockId,
    block: BlockId,
    call: InstId,
}

/// Recovers one loop-invariant JSON count decode from a counted natural loop.
fn plan_loop(
    function: &Function,
    loop_ref: &NaturalLoop,
    escaping: &crate::fast_hash::FastSet<LocalSlotId>,
    dominance: &super::dominance::DominanceInfo,
) -> Option<Plan> {
    let preheader = loop_ref.preheader?;
    let header = function.block(loop_ref.header)?;
    if header.params.is_empty() || loop_ref.latches.len() != 1 {
        return None;
    }
    let body = loop_ref
        .blocks
        .iter()
        .copied()
        .find(|&block| block != loop_ref.header)?;
    let Some(Terminator::CondBr {
        cond,
        then_target,
        then_args,
        else_target,
        else_args,
    }) = header.terminator.as_ref()
    else {
        return None;
    };
    if *then_target != body
        || !then_args.is_empty()
        || !else_args.is_empty()
        || !function.block(*else_target)?.params.is_empty()
    {
        return None;
    }
    let condition = defining_instruction(function, *cond)?;
    if condition.op != Op::ICmp
        || condition.immediate != Some(Immediate::CmpPredicate(CmpPredicate::Slt))
        || condition.operands.len() != 2
    {
        return None;
    }
    let counter = condition.operands[0];
    let bound = condition.operands[1];
    if !header.params.contains(&counter) {
        return None;
    }
    let Some(Terminator::Br {
        target,
        args: preheader_args,
    }) = function.block(preheader)?.terminator.as_ref()
    else {
        return None;
    };
    if *target != loop_ref.header || preheader_args.len() != header.params.len() {
        return None;
    }
    let counter_position = header
        .params
        .iter()
        .position(|&param| param == counter)?;
    if constant_i64(function, *preheader_args.get(counter_position)?)? != 0 {
        return None;
    }
    // A bound the loop only carries around arrives as a header parameter: judge the value the
    // preheader passes in.
    let bound = match header.params.iter().position(|&param| param == bound) {
        Some(position) => {
            let latch = loop_ref.latches.first()?;
            let carried = edge_args(function, *latch, loop_ref.header)?;
            if !carries(function, loop_ref, *carried.first()?.get(position)?, bound, 0) {
                return None;
            }
            *preheader_args.get(position)?
        }
        None => bound,
    };
    if !bound_is_positive(function, bound, loop_ref, preheader) {
        return None;
    }
    if !dominance.dominates(preheader, *else_target) {
        return None;
    }
    let (block, call) = json_count_call(function, loop_ref)?;
    let call_inst = function.instruction(call)?;
    if call_inst.operands.len() < 2
        || call_inst.result.is_none()
        || call_inst.origin == Some(PassOrigin::JsonDecodeCountHoist)
    {
        return None;
    }
    let source = call_inst.operands[0];
    let assoc = call_inst.operands[1];
    let assoc_inst = defining_instruction(function, assoc)?;
    if assoc_inst.op != Op::ConstBool || assoc_inst.immediate != Some(Immediate::Bool(true)) {
        return None;
    }
    if def_block(function, assoc).is_some_and(|block| loop_ref.contains(block)) {
        return None;
    }
    match function.value(source)?.def {
        ValueDef::Instruction { inst, .. } => {
            let load = function.instruction(inst)?;
            if load.op != Op::LoadLocal {
                return None;
            }
            let Some(Immediate::LocalSlot(slot)) = load.immediate else {
                return None;
            };
            let local = function.locals.get(slot.as_raw() as usize)?;
            if local.kind != LocalKind::PhpLocal
                || (slot.as_raw() as usize) < function.params.len()
                || escaping.contains(&slot)
                || slot_written_in_loop(function, loop_ref, slot)
            {
                return None;
            }
        }
        ValueDef::BlockParam { block, .. } => {
            if loop_ref.contains(block) || !dominance.dominates(block, preheader) {
                return None;
            }
        }
    }
    if !loop_runs_no_php_code(function, loop_ref, call) {
        return None;
    }
    Some(Plan {
        preheader,
        block,
        call,
    })
}

/// Returns the argument lists `from` passes to `to`, one per edge.
fn edge_args(function: &Function, from: BlockId, to: BlockId) -> Option<Vec<&[ValueId]>> {
    let edges: Vec<&[ValueId]> = match function.block(from)?.terminator.as_ref()? {
        Terminator::Br { target, args } if *target == to => vec![args],
        Terminator::CondBr {
            then_target,
            then_args,
            else_target,
            else_args,
            ..
        } => [(then_target, then_args), (else_target, else_args)]
            .into_iter()
            .filter(|(target, _)| **target == to)
            .map(|(_, args)| args.as_slice())
            .collect(),
        _ => Vec::new(),
    };
    Some(edges)
}

/// Returns whether `value` is `origin` itself, handed along unchanged through the parameters of
/// the loop's blocks.
fn carries(
    function: &Function,
    loop_ref: &NaturalLoop,
    value: ValueId,
    origin: ValueId,
    depth: usize,
) -> bool {
    if value == origin {
        return true;
    }
    let Some(ValueDef::BlockParam { block, index }) = function.value(value).map(|value| value.def)
    else {
        return false;
    };
    if depth > loop_ref.blocks.len() || !loop_ref.contains(block) || block == loop_ref.header {
        return false;
    }
    let mut incoming = 0;
    for &from in &loop_ref.blocks {
        let Some(edges) = edge_args(function, from, block) else {
            return false;
        };
        for args in edges {
            let Some(&arg) = args.get(index as usize) else {
                return false;
            };
            if !carries(function, loop_ref, arg, origin, depth + 1) {
                return false;
            }
            incoming += 1;
        }
    }
    incoming > 0
}

/// Returns the unique count-only JSON decode call of a loop and the block holding it.
fn json_count_call(function: &Function, loop_ref: &NaturalLoop) -> Option<(BlockId, InstId)> {
    let mut found = None;
    for &block_id in &loop_ref.blocks {
        for &id in &function.block(block_id)?.instructions {
            let inst = function.instruction(id)?;
            if is_json_count(inst) && found.replace((block_id, id)).is_some() {
                return None;
            }
        }
    }
    found
}

/// Returns whether `inst` is the count-only JSON decode.
fn is_json_count(inst: &Instruction) -> bool {
    inst.op == Op::RuntimeCall
        && matches!(
            inst.immediate,
            Some(Immediate::RuntimeCall(RuntimeCallTarget::Function(
                RuntimeFnId::JsonDecodeCount
            )))
        )
}

/// Returns whether every instruction of the loop, besides the probe, is one that cannot run
/// user code or touch the JSON state.
fn loop_runs_no_php_code(function: &Function, loop_ref: &NaturalLoop, call: InstId) -> bool {
    loop_ref.blocks.iter().all(|&block| {
        function.block(block).is_some_and(|block| {
            block.instructions.iter().all(|&id| {
                id == call
                    || function
                        .instruction(id)
                        .is_some_and(|inst| runs_no_php_code(inst.op))
            })
        })
    })
}

/// The opcodes a counted accumulation loop is made of, its string-argument guard included.
fn runs_no_php_code(op: Op) -> bool {
    matches!(
        op,
        Op::Nop
            | Op::LoadLocal
            | Op::StoreLocal
            | Op::UnsetLocal
            | Op::ReleaseLocalSlot
            | Op::ConstI64
            | Op::ConstF64
            | Op::ConstBool
            | Op::ConstNull
            | Op::ConstStr
            | Op::IsNull
            | Op::TypePredicate
            | Op::Warn
            | Op::ConcatReset
            | Op::MixedBox
            | Op::MixedUnbox
            | Op::MixedClone
            | Op::Acquire
            | Op::Release
            | Op::MixedNumericBinop
            | Op::IAdd
            | Op::ISub
            | Op::IMul
            | Op::IOverflows
            | Op::ICmp
            | Op::PushCallOperandOwner
            | Op::PopCallOperandOwner
    )
}

/// Rejects a loop whose source local is written, unset or released.
fn slot_written_in_loop(function: &Function, loop_ref: &NaturalLoop, slot: LocalSlotId) -> bool {
    for &block in &loop_ref.blocks {
        let Some(block) = function.block(block) else {
            return true;
        };
        for &id in &block.instructions {
            let Some(inst) = function.instruction(id) else {
                return true;
            };
            if matches!(
                inst.op,
                Op::StoreLocal | Op::UnsetLocal | Op::ReleaseLocalSlot | Op::ZeroLocalSlot
            ) && super::checked_int_sink::instruction_mentions_slot(inst, slot)
            {
                return true;
            }
        }
    }
    false
}

/// Returns true when the loop's `counter < bound` condition holds on entry.
fn bound_is_positive(
    function: &Function,
    bound: ValueId,
    loop_ref: &NaturalLoop,
    preheader: BlockId,
) -> bool {
    if constant_i64(function, bound).is_some_and(|bound| bound > 0) {
        return true;
    }
    let Some(add) = defining_instruction(function, bound) else {
        return false;
    };
    if add.op != Op::IAdd || add.operands.len() != 2 {
        return false;
    }
    for (argc, offset) in [
        (add.operands[0], add.operands[1]),
        (add.operands[1], add.operands[0]),
    ] {
        let Some(offset) = constant_i64(function, offset) else {
            continue;
        };
        if offset <= 0 {
            continue;
        }
        let Some(load) = defining_instruction(function, argc) else {
            continue;
        };
        let Some(Immediate::LocalSlot(slot)) = load.immediate else {
            continue;
        };
        if load.op == Op::LoadLocal
            && main_argc_slot(function, slot)
            && def_block(function, argc)
                .is_some_and(|block| !loop_ref.contains(block) && (block == function.entry || block == preheader))
        {
            return true;
        }
    }
    false
}

/// Returns the block defining `value`, when instruction-defined.
fn def_block(function: &Function, value: ValueId) -> Option<BlockId> {
    match function.value(value)?.def {
        ValueDef::Instruction { block, .. } | ValueDef::BlockParam { block, .. } => Some(block),
    }
}

/// Reads one integer constant value, if the value is defined by `const_i64`.
fn constant_i64(function: &Function, value: ValueId) -> Option<i64> {
    let inst = defining_instruction(function, value)?;
    if inst.op != Op::ConstI64 {
        return None;
    }
    match inst.immediate {
        Some(Immediate::I64(value)) => Some(value),
        _ => None,
    }
}

/// Caches the probe: the preheader marks the slot unfilled, and the block of the call is split
/// into the code before it, a block that runs the call when the slot is unfilled, and the rest,
/// which reads the slot.
fn apply(function: &mut Function, plan: Plan) -> bool {
    let block_index = plan.block.as_raw() as usize;
    let Some(position) = function.blocks[block_index]
        .instructions
        .iter()
        .position(|&id| id == plan.call)
    else {
        return false;
    };
    let Some(call_result) = function.instruction(plan.call).and_then(|call| call.result) else {
        return false;
    };
    let cache = function.add_local(None, IrType::I64, PhpType::Int, LocalKind::BorrowedTemp);
    let unfilled = push_int(function, plan.preheader, -1);
    push_store(function, plan.preheader, cache, unfilled);

    let rest = function.blocks[block_index].instructions.split_off(position + 1);
    function.blocks[block_index].instructions.pop();
    let terminator = function.blocks[block_index].terminator.take();
    let probe = new_block(function, "json.count.probe");
    let cont = new_block(function, "json.count.cont");

    let cached = push_load(function, plan.block, cache);
    let zero = push_int(function, plan.block, 0);
    let missing = push_instruction(
        function,
        plan.block,
        Op::ICmp,
        vec![cached, zero],
        Some(Immediate::CmpPredicate(CmpPredicate::Slt)),
        IrType::I64,
        PhpType::Bool,
    );
    function.blocks[block_index].terminator = missing.map(|cond| Terminator::CondBr {
        cond,
        then_target: probe,
        then_args: Vec::new(),
        else_target: cont,
        else_args: Vec::new(),
    });

    move_instruction(function, probe, plan.call);
    if let Some(call) = function.instruction_mut(plan.call) {
        call.origin = Some(PassOrigin::JsonDecodeCountHoist);
    }
    let result = push_load(function, cont, cache);
    for id in rest {
        move_instruction(function, cont, id);
    }
    let cont_index = cont.as_raw() as usize;
    function.blocks[cont_index].terminator = terminator;
    replace_all_uses(function, &HashMap::from_iter([(call_result, result)]));
    push_store(function, probe, cache, call_result);
    function.blocks[probe.as_raw() as usize].terminator = Some(Terminator::Br {
        target: cont,
        args: Vec::new(),
    });
    true
}

/// Appends an empty, parameterless block.
fn new_block(function: &mut Function, name: &str) -> BlockId {
    let id = BlockId::from_raw(function.blocks.len() as u32);
    function
        .blocks
        .push(BasicBlock::new(id, format!("{name}_{}", id.as_raw()), Vec::new()));
    id
}

/// Appends an existing instruction to `block` and rebinds its result's definition site.
fn move_instruction(function: &mut Function, block: BlockId, id: InstId) {
    let block_index = block.as_raw() as usize;
    let index = function.blocks[block_index].instructions.len() as u32;
    function.blocks[block_index].instructions.push(id);
    if let Some(result) = function.instruction(id).and_then(|inst| inst.result) {
        function.values[result.as_raw() as usize].def = ValueDef::Instruction {
            block,
            index,
            inst: id,
        };
    }
}

/// Appends an integer constant.
fn push_int(function: &mut Function, block: BlockId, value: i64) -> ValueId {
    push_instruction(
        function,
        block,
        Op::ConstI64,
        Vec::new(),
        Some(Immediate::I64(value)),
        IrType::I64,
        PhpType::Int,
    )
    .expect("an integer constant has a result")
}

/// Appends a load of the integer cache slot.
fn push_load(function: &mut Function, block: BlockId, slot: LocalSlotId) -> ValueId {
    push_instruction(
        function,
        block,
        Op::LoadLocal,
        Vec::new(),
        Some(Immediate::LocalSlot(slot)),
        IrType::I64,
        PhpType::Int,
    )
    .expect("a load has a result")
}

/// Appends a store into the integer cache slot.
fn push_store(function: &mut Function, block: BlockId, slot: LocalSlotId, value: ValueId) {
    push_instruction(
        function,
        block,
        Op::StoreLocal,
        vec![value],
        Some(Immediate::LocalSlot(slot)),
        IrType::Void,
        PhpType::Void,
    );
}

/// Appends one non-heap instruction to a block and materializes a result value when typed.
fn push_instruction(
    function: &mut Function,
    block: BlockId,
    op: Op,
    operands: Vec<ValueId>,
    immediate: Option<Immediate>,
    result_type: IrType,
    result_php_type: PhpType,
) -> Option<ValueId> {
    let block_index = block.as_raw() as usize;
    let position = function.blocks.get(block_index)?.instructions.len();
    let result = (!result_type.is_void()).then(|| {
        let value = ValueId::from_raw(function.values.len() as u32);
        function.values.push(crate::ir::Value {
            ir_type: result_type,
            php_type: result_php_type.clone(),
            def: ValueDef::Instruction {
                block,
                index: position as u32,
                inst: InstId::from_raw(function.instructions.len() as u32),
            },
            ownership: Ownership::NonHeap,
        });
        value
    });
    let mut inst = Instruction::new(
        op,
        operands,
        immediate,
        result,
        result_type,
        result_php_type,
        Ownership::NonHeap,
        op.default_effects(),
        None,
    );
    inst.origin = Some(PassOrigin::JsonDecodeCountHoist);
    let id = InstId::from_raw(function.instructions.len() as u32);
    function.instructions.push(inst);
    function.blocks[block_index].instructions.push(id);
    result
}
