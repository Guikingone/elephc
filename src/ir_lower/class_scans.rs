//! Purpose:
//! Answers questions about the whole class table once per lowered program.
//!
//! Called from:
//! - `crate::ir_lower::program` (installs the answers for one program).
//! - Expression lowering, for every call, condition and `new` that used to walk the table.
//!
//! Key details:
//! - The class table is fixed while a program is lowered, so each answer is computed at most once.
//! - A framework program declares thousands of classes and lowers tens of thousands of calls: one
//!   walk per call was most of the Symfony Demo's lowering.
//! - Outside an installed program (unit tests that lower a fragment) every answer is recomputed.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use super::context::LoweringContext;
use crate::fast_hash::{FastMap, FastSet};

/// The answers computed so far for the program being lowered.
#[derive(Default)]
struct ClassScans {
    /// Program classes the builtin contract describes, sorted.
    contract_classes: OnceCell<Rc<Vec<String>>>,
    /// Classes declaring or inheriting each method key, sorted.
    by_method: OnceCell<FastMap<String, Vec<String>>>,
    /// Whether initializing any class has an effect.
    any_initialization_effect: OnceCell<bool>,
    /// Whether initializing one class itself can raise a deprecation.
    initialization_reports: RefCell<FastMap<String, bool>>,
    /// Whether initializing one class creates enum cases.
    creates_enum_cases: RefCell<FastMap<String, bool>>,
    /// Where initializers name cases of backed enums.
    initializer_case_reads: OnceCell<Rc<super::class_enum_reads::InitializerCaseReads>>,
    /// Property names whose hook setter method exists on some class, sorted.
    property_hook_setters: OnceCell<Vec<String>>,
    /// Property names some class declares with a set hook.
    set_hook_properties: OnceCell<FastSet<String>>,
    /// Property names some class retains an abstract setter contract for.
    abstract_setter_properties: OnceCell<FastSet<String>>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Rc<ClassScans>>> = const { RefCell::new(None) };
    static WALKS: Cell<usize> = const { Cell::new(0) };
}

/// Keeps the answers of one program installed, restoring the previous ones when dropped.
pub(super) struct Installed(Option<Rc<ClassScans>>);

/// Starts answering for a new program.
pub(super) fn install() -> Installed {
    Installed(ACTIVE.with(|active| active.replace(Some(Rc::default()))))
}

impl Drop for Installed {
    fn drop(&mut self) {
        let previous = self.0.take();
        ACTIVE.with(|active| *active.borrow_mut() = previous);
    }
}

/// Returns the installed answers, or empty ones that live for this question only.
fn scans() -> Rc<ClassScans> {
    ACTIVE.with(|active| active.borrow().clone()).unwrap_or_default()
}

/// Counts one walk of the whole class table, for the complexity tests.
fn record_walk() {
    WALKS.with(|walks| walks.set(walks.get() + 1));
}

/// Returns how many whole-table walks this thread has done.
#[cfg(test)]
pub(super) fn walks() -> usize {
    WALKS.with(Cell::get)
}

/// Returns the program's classes that the builtin contract describes, sorted: the only ones that
/// can carry native operators, casts or truthiness adapters.
pub(super) fn contract_classes(ctx: &LoweringContext<'_, '_>) -> Rc<Vec<String>> {
    scans()
        .contract_classes
        .get_or_init(|| {
            record_walk();
            let mut names: Vec<String> = ctx
                .classes
                .keys()
                .filter(|name| elephc_builtin_contract::lookup_class(name).is_some())
                .cloned()
                .collect();
            names.sort_unstable();
            Rc::new(names)
        })
        .clone()
}

/// Returns the classes whose method table holds `key`, sorted.
pub(super) fn classes_with_method(ctx: &LoweringContext<'_, '_>, key: &str) -> Vec<String> {
    scans()
        .by_method
        .get_or_init(|| {
            record_walk();
            let mut index: FastMap<String, Vec<String>> = FastMap::default();
            for (name, class) in ctx.classes {
                for method in class.methods.keys() {
                    index.entry(method.clone()).or_default().push(name.clone());
                }
            }
            for names in index.values_mut() {
                names.sort_unstable();
            }
            index
        })
        .get(key)
        .cloned()
        .unwrap_or_default()
}


/// Returns the sorted property names that have a generated setter accessor in some class.
///
/// Dynamic property writes used to walk every class and every property-hook table for each
/// write. The class table is fixed while a program lowers, so the names are collected once.
pub(super) fn property_hook_setter_properties(ctx: &LoweringContext<'_, '_>) -> Vec<String> {
    scans()
        .property_hook_setters
        .get_or_init(|| {
            record_walk();
            let mut names = std::collections::BTreeSet::new();
            for info in ctx.classes.values() {
                for property in info.property_hooks.keys() {
                    if info.methods.contains_key(
                        &crate::names::php_symbol_key(
                            &crate::names::property_hook_set_method(property),
                        ),
                    ) {
                        names.insert(property.clone());
                    }
                }
            }
            names.into_iter().collect()
        })
        .clone()
}

/// Returns whether any class declares a set hook for `property`.
pub(super) fn has_set_hook_property(
    ctx: &LoweringContext<'_, '_>,
    property: &str,
) -> bool {
    scans()
        .set_hook_properties
        .get_or_init(|| {
            record_walk();
            let mut names = FastSet::default();
            for info in ctx.classes.values() {
                for (name, hooks) in &info.property_hooks {
                    if hooks.set {
                        names.insert(name.clone());
                    }
                }
            }
            names
        })
        .contains(property)
}

/// Returns whether any class retains an abstract setter contract for `property`.
pub(super) fn has_abstract_setter_property(
    ctx: &LoweringContext<'_, '_>,
    property: &str,
) -> bool {
    scans()
        .abstract_setter_properties
        .get_or_init(|| {
            record_walk();
            let mut names = FastSet::default();
            for info in ctx.classes.values() {
                for name in info.abstract_property_hooks.keys() {
                    if info.retained_abstract_setter(name).is_some() {
                        names.insert(name.clone());
                    }
                }
            }
            names
        })
        .contains(property)
}

/// Returns whether initializing any class of the program has an effect.
pub(super) fn any_initialization_effect(ctx: &LoweringContext<'_, '_>) -> bool {
    *scans().any_initialization_effect.get_or_init(|| {
        record_walk();
        ctx.classes
            .keys()
            .any(|class| super::property_default_errors::has_initialization_effect(ctx, class))
    })
}

/// Returns `compute()` for `class_name`, computed once per program.
pub(super) fn initialization_reports(class_name: &str, compute: impl FnOnce() -> bool) -> bool {
    let scans = scans();
    if let Some(answer) = scans.initialization_reports.borrow().get(class_name) {
        return *answer;
    }
    let answer = compute();
    scans.initialization_reports.borrow_mut().insert(class_name.to_string(), answer);
    answer
}

/// Returns whether initializing `class_name` creates enum cases, computed once per program.
pub(super) fn creates_enum_cases(ctx: &LoweringContext<'_, '_>, class_name: &str) -> bool {
    let scans = scans();
    if let Some(answer) = scans.creates_enum_cases.borrow().get(class_name) {
        return *answer;
    }
    let tables = super::initializer_reads::ConstantTables { classes: ctx.classes, interfaces: ctx.interfaces };
    let answer = !super::class_enum_reads::initialization_enum_cases(tables, ctx.enums, class_name).is_empty();
    scans.creates_enum_cases.borrow_mut().insert(class_name.to_string(), answer);
    answer
}

/// Returns where the program's initializers name cases of backed enums.
pub(super) fn initializer_case_reads(
    ctx: &LoweringContext<'_, '_>,
) -> Rc<super::class_enum_reads::InitializerCaseReads> {
    scans()
        .initializer_case_reads
        .get_or_init(|| {
            record_walk();
            let tables = super::initializer_reads::ConstantTables { classes: ctx.classes, interfaces: ctx.interfaces };
            Rc::new(super::class_enum_reads::InitializerCaseReads::collect(tables, ctx.enums, ctx.functions))
        })
        .clone()
}
