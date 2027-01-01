//! Purpose:
//! Lists the enum cases php creates when it initializes a class: the ones its constants and
//! property defaults evaluate.
//!
//! Called from:
//! - `crate::ir_lower::property_default_errors` before the first `new` or static-property access.
//! - `crate::codegen::class_enum_init`, which emits one routine per class that has such cases, and
//!   the dynamic-new record table, which flags those classes.
//!
//! Key details:
//! - A case is an object, so WHEN it is created decides the number of every object after it
//!   (`var_dump()`'s `#N`, `spl_object_id()`). `new Terminal()` creates `AnsiColorMode::Ansi4`
//!   first because `Terminal::DEFAULT_COLOR_MODE` names it.
//! - A case an initializer names is created alone, even for a backed enum, whose cases php creates
//!   together as soon as an ordinary expression reads one. [`InitializerCaseReads`] tells the two
//!   kinds of read apart; a backed enum no initializer names never needs the distinction.
//! - Order is php-src's: ancestors first, then per class the constant table, the instance
//!   defaults and the class's own static defaults.

use super::initializer_reads::{
    constant_table, initialization_chain, lookup_constant_value, own_initialization_defaults,
    visit_constant_reads, ConstantTables, MAX_CONSTANT_FOLLOW_DEPTH,
};
use crate::fast_hash::{FastMap, FastSet};
use crate::parser::ast::{Expr, ExprKind, StaticReceiver};
use crate::span::Span;
use crate::types::{EnumInfo, FunctionSig};

/// The backed enums whose cases constants, property defaults or parameter defaults name, and where.
#[derive(Default)]
pub(crate) struct InitializerCaseReads {
    /// Backed enums with at least one such read: their cases can exist one without the others.
    pub(crate) enums: std::collections::BTreeSet<String>,
    /// The spans of those reads.
    pub(crate) spans: FastSet<Span>,
}

impl InitializerCaseReads {
    /// Walks every initializer the program declares.
    pub(crate) fn collect(
        tables: ConstantTables<'_>,
        enums: &FastMap<String, EnumInfo>,
        functions: &FastMap<String, FunctionSig>,
    ) -> Self {
        let mut reads = Self::default();
        if enums.values().all(|info| info.backing_type.is_none()) {
            return reads;
        }
        for (name, class) in tables.classes {
            let methods = class.methods.values().chain(class.static_methods.values());
            let initializers = class
                .constants
                .values()
                .chain(class.defaults.iter().flatten())
                .chain(class.static_defaults.iter().flatten())
                .chain(methods.flat_map(|method| method.defaults.iter().flatten()));
            for initializer in initializers {
                reads.record(tables, enums, name, initializer);
            }
        }
        for (name, interface) in tables.interfaces {
            for value in interface.constants.values() {
                reads.record(tables, enums, name, value);
            }
        }
        for default in functions.values().flat_map(|function| function.defaults.iter().flatten()) {
            reads.record(tables, enums, "", default);
        }
        reads
    }

    /// Records the backed cases `expr`, an initializer of class-like `scope`, names directly.
    fn record(
        &mut self,
        tables: ConstantTables<'_>,
        enums: &FastMap<String, EnumInfo>,
        scope: &str,
        expr: &Expr,
    ) {
        visit_constant_reads(expr, &mut |read| {
            let ExprKind::ScopedConstantAccess { receiver, name } = &read.kind else { return };
            let Some(class) = receiver_class(tables, scope, receiver) else { return };
            if enums.get(&class).is_some_and(|info| {
                info.backing_type.is_some() && info.cases.iter().any(|case| &case.name == name)
            }) {
                self.enums.insert(class);
                self.spans.insert(read.span);
            }
        });
    }
}

/// The class a constant read of an initializer names, or `None` when only run time knows it.
fn receiver_class(tables: ConstantTables<'_>, scope: &str, receiver: &StaticReceiver) -> Option<String> {
    match receiver {
        StaticReceiver::Named(written) => Some(written.as_str().trim_start_matches('\\').to_string()),
        StaticReceiver::Self_ | StaticReceiver::Static => Some(scope.to_string()),
        StaticReceiver::Parent => tables.classes.get(scope).and_then(|class| class.parent.clone()),
        StaticReceiver::Generic(_) | StaticReceiver::Dynamic(_) => None,
    }
}

/// The `(enum, case)` pairs initializing `class_name` creates, in php's order.
pub(crate) fn initialization_enum_cases(
    tables: ConstantTables<'_>,
    enums: &FastMap<String, EnumInfo>,
    class_name: &str,
) -> Vec<(String, String)> {
    let mut cases = Vec::new();
    if enums.is_empty() {
        return cases;
    }
    for owner in initialization_chain(tables, class_name) {
        if tables.classes.get(&owner).is_none_or(|class| class.is_internal) {
            continue;
        }
        for (holder, name) in constant_table(tables, &owner) {
            let value = tables
                .classes
                .get(&holder)
                .and_then(|class| class.constants.get(&name))
                .or_else(|| tables.interfaces.get(&holder).and_then(|interface| interface.constants.get(&name)));
            if let Some(value) = value {
                collect(tables, enums, &holder, value, 0, &mut cases);
            }
        }
        for slot in own_initialization_defaults(tables, &owner) {
            collect(tables, enums, &slot.declaring, &slot.default, 0, &mut cases);
        }
    }
    cases
}

/// Appends the cases `expr` evaluates in class `scope`, following class constants; `depth` bounds
/// a constant cycle.
fn collect(
    tables: ConstantTables<'_>,
    enums: &FastMap<String, EnumInfo>,
    scope: &str,
    expr: &Expr,
    depth: usize,
    cases: &mut Vec<(String, String)>,
) {
    // Only the branch php takes is evaluated: `T::A ? T::B : T::C` never creates `T::C`.
    match &expr.kind {
        ExprKind::Ternary { condition, then_expr, else_expr } => {
            collect(tables, enums, scope, condition, depth, cases);
            let taken = known_truth(tables, enums, scope, condition, depth);
            if taken != Some(false) {
                collect(tables, enums, scope, then_expr, depth, cases);
            }
            if taken != Some(true) {
                collect(tables, enums, scope, else_expr, depth, cases);
            }
            return;
        }
        ExprKind::ShortTernary { value, default } => {
            collect(tables, enums, scope, value, depth, cases);
            if known_truth(tables, enums, scope, value, depth) != Some(true) {
                collect(tables, enums, scope, default, depth, cases);
            }
            return;
        }
        ExprKind::ArrayLiteral(items) => {
            for item in items {
                collect(tables, enums, scope, item, depth, cases);
            }
            return;
        }
        _ => {}
    }
    visit_constant_reads(expr, &mut |read| {
        let ExprKind::ScopedConstantAccess { receiver, name } = &read.kind else { return };
        let Some(class) = receiver_class(tables, scope, receiver) else { return };
        if let Some(info) = enums.get(&class) {
            if info.cases.iter().any(|case| &case.name == name) {
                if !cases.iter().any(|(seen, case)| *seen == class && case == name) {
                    cases.push((class, name.clone()));
                }
                return;
            }
        }
        if depth < MAX_CONSTANT_FOLLOW_DEPTH {
            if let Some((owner, value)) = lookup_constant_value(&tables, &class, name) {
                collect(tables, enums, &owner, &value, depth + 1, cases);
            }
        }
    });
}

/// The truth of an initializer's condition when its source settles it: a literal, an enum case
/// (an object, always true), or a class constant holding one of those.
fn known_truth(
    tables: ConstantTables<'_>,
    enums: &FastMap<String, EnumInfo>,
    scope: &str,
    expr: &Expr,
    depth: usize,
) -> Option<bool> {
    match &expr.kind {
        ExprKind::BoolLiteral(value) => Some(*value),
        ExprKind::IntLiteral(value) => Some(*value != 0),
        ExprKind::StringLiteral(text) => Some(!matches!(text.as_str(), "" | "0")),
        ExprKind::Null => Some(false),
        ExprKind::Not(inner) => known_truth(tables, enums, scope, inner, depth).map(|truth| !truth),
        ExprKind::ScopedConstantAccess { receiver, name } => {
            let class = receiver_class(tables, scope, receiver)?;
            if enums.get(&class).is_some_and(|info| info.cases.iter().any(|case| &case.name == name)) {
                return Some(true);
            }
            if depth >= MAX_CONSTANT_FOLLOW_DEPTH {
                return None;
            }
            let (owner, value) = lookup_constant_value(&tables, &class, name)?;
            known_truth(tables, enums, &owner, &value, depth + 1)
        }
        _ => None,
    }
}
