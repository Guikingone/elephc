//! Purpose:
//! Grows the runtime-guard seed inside one checker pass instead of discarding the pass.
//!
//! Called from:
//! - `driver::check_bodies`, once the method fixpoint and the function return rounds settled.
//!
//! Key details:
//! - A full restart re-walks every body under the larger seed, although a body that never asked
//!   the guard set about a new span, and never queried an exception summary that moved, answers
//!   exactly as before (`BodyProbes`). The warm restart rebuilds the summaries and re-walks only
//!   the bodies whose recorded probes depend on the change.
//! - The re-walks are the same operations the pass already repeats on a dirty checker: a function
//!   is resolved again with its current parameter types, a method body goes through the worklist.
//!   When a signature moved, the ordinary return rounds run again for everything.
//! - Anything that cannot be re-walked this way (an error already collected, no summaries) leaves
//!   the seed to the full restart at the end of `check_types_impl`, which stays the reference:
//!   `ELEPHC_CHECK_GATE` compares the two on the whole `CheckResult`.

use crate::errors::CompileError;
use crate::fast_hash::FastSet as HashSet;
use crate::parser::ast::Program;
use crate::types::traits::FlattenedClass;

use super::super::Checker;

impl Checker {
    /// Drops the caches keyed by the class table, as the method fixpoint does at each pass.
    fn reset_class_derived_caches(&mut self) {
        *self.method_owners.borrow_mut() = None;
        self.named_methods.borrow_mut().0 = usize::MAX;
        *self.named_ref_params.borrow_mut() = None;
        self.subtype_dispatch_cache.borrow_mut().1.clear();
        self.descendant_classes_cache.borrow_mut().1.clear();
        self.interface_implementers_cache.borrow_mut().1.clear();
        self.method_impl_users_index = None;
    }

    /// Re-resolves inferred function returns and re-checks the methods until neither moves.
    ///
    /// A free function is resolved at its first call, before any method body is checked, so a
    /// function returning a method's result kept the method's placeholder type. Each round
    /// advances one forwarding edge, so the limit allows the whole declaration chain.
    pub(super) fn settle_function_returns(
        &mut self,
        methods_to_check: &[FlattenedClass],
        errors: &mut Vec<CompileError>,
    ) -> Result<(), CompileError> {
        let return_round_limit = self.fn_decls.len().saturating_add(1).max(3);
        for _ in 0..return_round_limit {
            let returns_before: crate::fast_hash::FastMap<String, crate::types::PhpType> = self
                .functions
                .iter()
                .map(|(name, sig)| (name.clone(), sig.return_type.clone()))
                .collect();
            if !self.reinfer_undeclared_function_returns() {
                break;
            }
            // Re-resolving narrows a return back to what its call-site parameter types imply,
            // which undid the dynamic-only widening: re-apply it before the methods read it.
            self.widen_dynamic_only_passthrough_returns();
            let moved: Vec<String> = self
                .functions
                .iter()
                .filter(|(name, sig)| returns_before.get(*name) != Some(&sig.return_type))
                .map(|(name, _)| name.clone())
                .collect();
            self.method_worklist.functions_moved(moved.iter().map(String::as_str));
            self.type_check_methods_until_stable(methods_to_check, errors)?;
        }
        Ok(())
    }

    /// Installs every runtime-guarded argument this pass recorded in a callable body, rebuilds
    /// the exception summaries, and re-walks only the bodies those two changes can reach.
    ///
    /// Repeats until the recorded set is inside the seed, as the full restart does. Does nothing
    /// unless the warm strategy is active and the pass has no error yet.
    pub(super) fn converge_guard_seed(
        &mut self,
        program: &Program,
        methods_to_check: &[FlattenedClass],
        errors: &mut Vec<CompileError>,
    ) -> Result<(), CompileError> {
        if !self.warm_seed_restart || !errors.is_empty() {
            return Ok(());
        }
        loop {
            if !self.entered_exception_region || self.exception_analysis.is_none() {
                return Ok(());
            }
            let mut seed = crate::optimize::installed_scalar_guard_arg_sites();
            if self.summary_scalar_guard_arg_sites.is_subset(&seed) {
                return Ok(());
            }
            let added: HashSet<crate::span::Span> =
                self.summary_scalar_guard_arg_sites.difference(&seed).copied().collect();
            seed.extend(self.summary_scalar_guard_arg_sites.iter().copied());
            crate::optimize::replace_installed_scalar_guard_arg_sites(seed);
            let fresh = crate::optimize::CheckerExceptionAnalysis::new(program, &self.exception_registered_parents);
            let moved = self
                .exception_analysis
                .as_ref()
                .is_none_or(|old| old.differing_summaries(&fresh) > 0);
            self.exception_analysis = Some(fresh);

            let mut functions: Vec<String> = self
                .function_probes
                .iter()
                .filter(|(name, probes)| probes.depends_on(&added, moved) && self.fn_decls.contains_key(*name))
                .map(|(name, _)| name.clone())
                .collect();
            functions.sort();
            let units = self.method_worklist.units_depending_on(&added, moved);
            let functions_before = self.functions.clone();
            let classes_before = self.classes.clone();
            for name in functions {
                let (Some(decl), Some(params)) = (
                    self.fn_decls.get(&name).cloned(),
                    self.last_function_walk_params.get(&name).cloned(),
                ) else {
                    continue;
                };
                // As `reinfer_undeclared_function_returns`: the first resolution reported the
                // diagnostics, and a walk that refuses now leaves the signature it had.
                // A function the first walks reached before the methods settled is walked
                // again against the table those walks saw, which is what a full restart does.
                let early = self.function_walked_early.contains(&name) && self.early_classes.is_some();
                if early {
                    // The settled table is parked in `early_classes` while the walk runs.
                    std::mem::swap(&mut self.classes, self.early_classes.as_mut().expect("snapshot"));
                    self.reset_class_derived_caches();
                }
                let _ = self.resolve_function_signature(&name, &decl, params);
                if early {
                    std::mem::swap(&mut self.classes, self.early_classes.as_mut().expect("snapshot"));
                    self.reset_class_derived_caches();
                }
            }
            self.method_worklist.force_only(units);
            self.type_check_methods_until_stable(methods_to_check, errors)?;
            if self.functions != functions_before || self.classes != classes_before {
                self.settle_function_returns(methods_to_check, errors)?;
            }
            if !errors.is_empty() {
                return Ok(());
            }
        }
    }
}
