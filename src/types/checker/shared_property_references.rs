//! Purpose:
//! Finds the typed properties that join a reference something else already holds
//! (`$o->i = &$v; $o->j = &$v;`, or `$o->i = &$v` on an untyped by-reference parameter).
//!
//! Called from:
//! - `Checker::propagate_widened_ref_params()`, before any body is checked.
//!
//! Key details:
//! - A reference cell has one payload representation, shared by every holder. A property that is
//!   the only typed holder may keep its raw one (the variable adopts the property's cell); any
//!   other binding needs the boxed cell every holder understands, so the slot is stored boxed.
//! - A bind inside a loop counts as repeated: the next turn finds the variable already bound.
//! - A receiver whose class the body does not show matches every class declaring the property.

use crate::fast_hash::{FastMap, FastSet};
use crate::parser::ast::visit::{param_property_reference_pair, walk_stmts};
use crate::parser::ast::{ExprKind, Stmt, StmtKind};

/// One `$receiver->property = &$variable` statement of a body.
#[derive(Clone, PartialEq, Eq, Hash)]
struct PropertyBind {
    receiver: Option<String>,
    property: String,
    variable: String,
}

/// Collects the property binds of `stmts` at any depth; `$this` is spelled `this`.
fn property_binds(stmts: &[Stmt]) -> Vec<PropertyBind> {
    let mut binds = Vec::new();
    walk_stmts(stmts, &mut |stmt| {
        if let Some((object, property, variable)) = param_property_reference_pair(stmt) {
            binds.push(PropertyBind {
                receiver: match &object.kind {
                    ExprKind::This => Some("this".to_string()),
                    ExprKind::Variable(name) => Some(name.clone()),
                    _ => None,
                },
                property: property.to_string(),
                variable: variable.to_string(),
            });
        }
    });
    binds
}

/// Returns the class every `$name = new C` of `body` gives `name`, when they agree and nothing
/// else assigns it.
fn constructed_class(body: &[Stmt], name: &str) -> Option<String> {
    let mut found: Option<String> = None;
    let mut agree = true;
    walk_stmts(body, &mut |stmt| {
        let StmtKind::Assign { name: target, value } = &stmt.kind else {
            return;
        };
        if target != name {
            return;
        }
        match &value.kind {
            ExprKind::NewObject { class_name, .. } => {
                let class = class_name.as_str().trim_start_matches('\\').to_string();
                agree &= found.as_ref().is_none_or(|known| *known == class);
                found = Some(class);
            }
            _ => agree = false,
        }
    });
    found.filter(|_| agree)
}

/// Returns the `(class, property)` pairs of `body` bound to a reference another holder shares.
///
/// `class` is the lexical class of the body (`$this`), and `boxed_param` tells whether a name is
/// a by-reference parameter whose incoming cell is boxed. The class is `None` when the body does
/// not show the receiver's.
pub(super) fn shared_property_binds(
    body: &[Stmt],
    class: Option<&str>,
    boxed_param: &dyn Fn(&str) -> bool,
) -> Vec<(Option<String>, String)> {
    let binds = property_binds(body);
    if binds.is_empty() {
        return Vec::new();
    }
    let mut repeated: FastSet<PropertyBind> = FastSet::default();
    walk_stmts(body, &mut |stmt| {
        if matches!(stmt.kind, StmtKind::While { .. } | StmtKind::DoWhile { .. }
            | StmtKind::For { .. } | StmtKind::Foreach { .. })
        {
            repeated.extend(property_binds(std::slice::from_ref(stmt)));
        }
    });
    let mut holders: FastMap<&str, usize> = FastMap::default();
    for bind in &binds {
        *holders.entry(bind.variable.as_str()).or_default() += 1;
    }
    binds.iter()
        .filter(|bind| {
            holders[bind.variable.as_str()] > 1
                || repeated.contains(*bind)
                || boxed_param(&bind.variable)
        })
        .map(|bind| {
            let class = match bind.receiver.as_deref() {
                Some("this") => class.map(str::to_string),
                Some(name) => constructed_class(body, name),
                None => None,
            };
            (class, bind.property.clone())
        })
        .collect()
}
