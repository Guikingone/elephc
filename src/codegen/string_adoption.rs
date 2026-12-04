//! Purpose:
//! Lets a `string` argument converted from a boxed `mixed` move into its call-operand owner
//! instead of being duplicated by `acquire` and then freed by `release`.
//!
//! Called from:
//! - `crate::codegen::context::FunctionContext::new()` plans the pairs once per function.
//! - `lower_inst::ownership::{lower_acquire, lower_release}` emit them.
//!
//! Key details:
//! - The pattern is `vB = acquire vA` followed, later in the same block, by `release vA`, where
//!   `vA` is the `string` result of a `cast` from `mixed` or a union and those are its only two
//!   uses. Typed call boundaries produce it for every `f($cell)` reaching a `string` parameter.
//! - That release is a plain `__rt_heap_free_safe`: the cast result owns any live heap block it
//!   points at, and its scratch results are skipped. `__rt_str_adopt` keeps exactly the pointers
//!   that call would free (retagging a transient block as owned, as persistence would) and
//!   persists every other one, which is what `acquire` did. The block then has one owner, `vB`,
//!   and dropping the release frees it exactly once.
//! - x86_64 only: other targets keep the duplicate and its release.

use std::collections::HashSet;

use crate::codegen_support::platform::Arch;
use crate::ir::{Function, InstId, Op, ValueDef, ValueId};
use crate::types::PhpType;

/// The acquires that adopt their operand and the releases that adoption replaces.
#[derive(Default)]
pub(crate) struct StringAdoptions {
    acquires: HashSet<InstId>,
    releases: HashSet<InstId>,
}

impl StringAdoptions {
    /// Plans every adoptable pair of `function` for `arch`.
    pub(crate) fn plan(function: &Function, arch: Arch) -> Self {
        let mut plan = Self::default();
        if arch != Arch::X86_64 {
            return plan;
        }
        let uses = function.value_use_counts();
        for block in &function.blocks {
            for (position, &inst_id) in block.instructions.iter().enumerate() {
                let Some(inst) = function.instruction(inst_id) else {
                    continue;
                };
                if inst.op != Op::Acquire || inst.immediate.is_some() || inst.operands.len() != 1 {
                    continue;
                }
                let source = inst.operands[0];
                if uses.get(&source) != Some(&2) || !adoptable_cast_result(function, source) {
                    continue;
                }
                let next_use = block.instructions[position + 1..].iter().copied().find(|&later| {
                    function.instruction(later).is_some_and(|later| later.operands.contains(&source))
                });
                let Some(release) = next_use else {
                    continue;
                };
                if function.instruction(release).is_some_and(|release| {
                    release.op == Op::Release && release.operands.len() == 1
                }) {
                    plan.acquires.insert(inst_id);
                    plan.releases.insert(release);
                }
            }
        }
        plan
    }

    /// Reports whether this acquire takes over its operand's block.
    pub(crate) fn adopts(&self, inst: InstId) -> bool {
        self.acquires.contains(&inst)
    }

    /// Reports whether this release was handed to an adopting acquire.
    pub(crate) fn released_by_adoption(&self, inst: InstId) -> bool {
        self.releases.contains(&inst)
    }
}

/// Accepts the owned `string` result of a `cast` from a boxed value, whose release is plain.
fn adoptable_cast_result(function: &Function, value: ValueId) -> bool {
    let Some(metadata) = function.value(value) else {
        return false;
    };
    if metadata.php_type.codegen_repr() != PhpType::Str || !metadata.ownership.may_require_release() {
        return false;
    }
    let ValueDef::Instruction { inst, .. } = metadata.def else {
        return false;
    };
    let Some(cast) = function.instruction(inst) else {
        return false;
    };
    cast.op == Op::Cast
        && !cast.creates_transient_string()
        && !cast.string_release_is_noop()
        && cast.operands.first().and_then(|source| function.value(*source)).is_some_and(|source| {
            matches!(source.php_type.codegen_repr(), PhpType::Mixed | PhpType::Union(_))
        })
}
