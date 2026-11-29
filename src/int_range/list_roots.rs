//! Purpose:
//! Keeps a proven two-dimensional list write (`ArithKind::NestedDim`) only when every other use
//! of its root local in the same body is one that a typed `array<array<T>>` root serves exactly
//! as the boxed `array<mixed>` storage it would otherwise have been converted to.
//!
//! Called from:
//! - `crate::int_range::analyze_program()`, after the list-shape pass recorded its verdicts.
//!
//! Key details:
//! - A proven write keeps the root's packed storage for the rest of the body, so every reader
//!   of that storage sees typed slots. A typed scalar read of a missing key does not behave like
//!   a boxed one (it yields `0.0` instead of `null`), and a typed row copy carries the same
//!   hazard further. So a root is CLEAN only when each occurrence of it is a proven write, a
//!   two-level element read the list pass proved in range (`ArithKind::NestedDimRead`), a
//!   `count()`, a whole-value printer (`json_encode`, `var_dump`, ...), a reassignment from an
//!   array literal, or a by-value argument to a user-function parameter that is itself clean.
//! - Anything else (a row read, a copy, a return, a closure capture, a `foreach`, any other
//!   write, an unproven read, also one in dead code) makes the root unclean, and every
//!   `NestedDim` verdict for it in that body is cleared, which leaves the baseline storage.
//! - A write keeps its root typed only when that root is also a local of the body bound by a
//!   single array literal: never a parameter, whose static type does not fix its layout.
//!   Clean parameters still matter, because passing a typed root to one keeps the root clean.
//! - A `Runtime(..)` node hides its operands from this walk, so it makes every root unclean.
//! - Parameter cleanliness is a greatest fixpoint over the user functions: recursion adds no
//!   reads, so assuming a parameter clean until one of its uses refutes it is sound.

use std::collections::{HashMap, HashSet};

use crate::parser::ast::{ClassMethod, Expr, ExprKind, Stmt, StmtKind};
use crate::span::Span;

use super::scan::{
    collect_reads_expr, expr_writes, root_variable, stmt_writes, symbol_key, walk_stmts, Node,
    Param,
};
use super::{ArithKind, Facts};

/// Builtins that only read a whole array value and hand none of its storage back.
const WHOLE_VALUE_READERS: &[&str] = &["json_encode", "var_dump", "print_r", "var_export"];

/// One function-like body together with the parameters it binds.
struct Body<'a> {
    params: &'a [Param],
    stmts: &'a [Stmt],
    /// The user-function key, for a plain function declaration.
    function: Option<String>,
}

/// Clears every `NestedDim` verdict whose root is not clean in its body.
pub(crate) fn restrict_to_clean_roots(program: &[Stmt], facts: &mut Facts) {
    let mut bodies = vec![Body { params: &[], stmts: program, function: None }];
    walk_stmts(program, true, &mut |node| match node {
        Node::Stmt(stmt) => match &stmt.kind {
            StmtKind::FunctionDecl { name, params, body, .. } => {
                bodies.push(Body { params, stmts: body, function: Some(symbol_key(name)) });
            }
            StmtKind::ClassDecl { methods, .. }
            | StmtKind::InterfaceDecl { methods, .. }
            | StmtKind::TraitDecl { methods, .. }
            | StmtKind::EnumDecl { methods, .. } => push_methods(methods, &mut bodies),
            _ => {}
        },
        Node::Expr(expr) => {
            if let ExprKind::Closure { params, body, .. } = &expr.kind {
                bodies.push(Body { params, stmts: body, function: None });
            }
        }
    });
    // Greatest fixpoint: every by-value parameter of a user function starts clean.
    let mut clean_params: HashMap<String, Vec<bool>> = HashMap::new();
    for body in &bodies {
        let Some(key) = &body.function else { continue };
        let own: Vec<bool> = body.params.iter().map(|param| !param.3).collect();
        let entry = clean_params.entry(key.clone()).or_insert_with(|| own.clone());
        // Several declarations of one name (conditional definitions): all must agree.
        if entry.len() != own.len() {
            entry.iter_mut().for_each(|clean| *clean = false);
        }
    }
    loop {
        let mut changed = false;
        for body in &bodies {
            let Some(key) = &body.function else { continue };
            let uses = RootUses::collect(body.stmts, facts, &clean_params);
            let verdicts: Vec<bool> = body.params.iter().map(|param| uses.is_clean(&param.0)).collect();
            let entry = clean_params.get_mut(key).expect("seeded above");
            for (clean, verdict) in entry.iter_mut().zip(verdicts) {
                if *clean && !verdict {
                    *clean = false;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut unclean_writes: Vec<Span> = Vec::new();
    for body in &bodies {
        let uses = RootUses::collect(body.stmts, facts, &clean_params);
        unclean_writes.extend(uses.writes.iter()
            .filter(|(root, _)| !uses.is_typed_root(root, body.params))
            .map(|(_, span)| *span));
    }
    for span in unclean_writes {
        if let Some(verdict) = facts.get_mut(&(span, ArithKind::NestedDim)) {
            *verdict = false;
        }
    }
}

/// Adds the method bodies of one class-like declaration.
fn push_methods<'a>(methods: &'a [ClassMethod], bodies: &mut Vec<Body<'a>>) {
    for method in methods {
        bodies.push(Body { params: &method.params, stmts: &method.body, function: None });
    }
}

/// How the locals of one body are used, as far as list-root cleanliness is concerned.
#[derive(Default)]
struct RootUses {
    /// Every `$name` node.
    occurrences: HashMap<String, usize>,
    /// The `$name` nodes that sit in an accepted position.
    accepted: HashMap<String, usize>,
    /// Names some construct rebinds, writes or captures.
    refuted: HashSet<String>,
    /// Proven nested-dim write statements, by root.
    writes: Vec<(String, Span)>,
    /// Plain `$name = [...]` statements, by name.
    literal_assigns: HashMap<String, usize>,
    /// Set when the body holds a node whose operands this walk cannot see (`Runtime(..)`).
    opaque: bool,
}

impl RootUses {
    /// Walks one body (not nested function or closure bodies).
    fn collect(stmts: &[Stmt], facts: &Facts, clean_params: &HashMap<String, Vec<bool>>) -> Self {
        let proven = |span: Span, kind: ArithKind| facts.get(&(span, kind)).copied().unwrap_or(false);
        let mut uses = RootUses::default();
        walk_stmts(stmts, false, &mut |node| match node {
            Node::Stmt(stmt) => uses.stmt(stmt, &proven),
            Node::Expr(expr) => uses.expr(expr, &proven, clean_params),
        });
        uses
    }

    /// Returns whether every use of `name` is an accepted one.
    fn is_clean(&self, name: &str) -> bool {
        !self.opaque
            && !self.refuted.contains(name)
            && self.occurrences.get(name).copied().unwrap_or(0)
                == self.accepted.get(name).copied().unwrap_or(0)
    }

    /// Returns whether a proven write may keep `name` as a typed root.
    ///
    /// Beyond being clean, the root must be a local of this body bound by exactly one array
    /// literal. A parameter's static type is no layout guarantee (a caller may pass storage
    /// already widened to boxed slots, and an untyped or `mixed` parameter lives in a boxed
    /// frame slot), and a second binding could give the slot a different representation.
    fn is_typed_root(&self, name: &str, params: &[Param]) -> bool {
        self.is_clean(name)
            && !params.iter().any(|param| param.0 == name)
            && self.literal_assigns.get(name).copied() == Some(1)
    }

    /// Counts one accepted `$name` node.
    fn accept(&mut self, name: &str) {
        *self.accepted.entry(name.to_string()).or_default() += 1;
    }

    /// Applies one statement node.
    fn stmt(&mut self, stmt: &Stmt, proven: &dyn Fn(Span, ArithKind) -> bool) {
        match &stmt.kind {
            StmtKind::Assign { name, value } => {
                // Every row must be a literal written right here: a row taken from a parameter or
                // a copy of one can carry boxed (`array<mixed>`-layout) storage that only its static
                // type calls `array<float>`, and the typed in-place write would read its cells raw.
                if literal_of_row_literals(value) {
                    *self.literal_assigns.entry(name.clone()).or_default() += 1;
                } else {
                    self.refuted.insert(name.clone());
                }
            }
            StmtKind::NestedArrayAssign { target, .. } => {
                match super::analyzer::two_dim_local_target(target) {
                    Some((root, _, _)) if proven(stmt.span, ArithKind::NestedDim) => {
                        self.accept(root);
                        self.writes.push((root.to_string(), stmt.span));
                    }
                    _ => {
                        if let Some(root) = root_variable(target) {
                            self.refuted.insert(root.to_string());
                        }
                    }
                }
            }
            _ => stmt_writes(stmt, &mut self.refuted),
        }
    }

    /// Applies one expression node.
    fn expr(
        &mut self,
        expr: &Expr,
        proven: &dyn Fn(Span, ArithKind) -> bool,
        clean_params: &HashMap<String, Vec<bool>>,
    ) {
        expr_writes(expr, &mut self.refuted);
        match &expr.kind {
            ExprKind::Variable(name) => {
                *self.occurrences.entry(name.clone()).or_default() += 1;
            }
            ExprKind::ArrayAccess { array, .. } => {
                if let Some(root) = two_level_root(expr) {
                    if proven(expr.span, ArithKind::NestedDimRead) {
                        self.accept(root);
                    }
                }
                // A third subscript reads below an element; leave such a root boxed.
                if let Some(root) = two_level_root(array) {
                    self.refuted.insert(root.to_string());
                }
            }
            ExprKind::FunctionCall { name, args } => {
                let key = symbol_key(name.as_str());
                let positional = args.iter()
                    .all(|arg| !matches!(arg.kind, ExprKind::NamedArg { .. } | ExprKind::Spread(_)));
                if !positional {
                    return;
                }
                for (position, arg) in args.iter().enumerate() {
                    let ExprKind::Variable(variable) = &arg.kind else { continue };
                    let accepted = match key.as_str() {
                        "count" | "sizeof" => args.len() == 1,
                        _ if WHOLE_VALUE_READERS.contains(&key.as_str()) => true,
                        _ => clean_params.get(&key)
                            .and_then(|params| params.get(position).copied())
                            .unwrap_or(false),
                    };
                    if accepted {
                        self.accept(variable);
                    }
                }
            }
            ExprKind::Closure { .. } => collect_reads_expr(expr, &mut self.refuted),
            ExprKind::ClosureCall { var, .. } => {
                self.refuted.insert(var.clone());
            }
            // Its operands are not walked, so nothing in this body can be proven clean.
            ExprKind::Runtime(_) => self.opaque = true,
            _ => {}
        }
    }
}

/// Returns whether `expr` is a `$root[...][...]` element read of a plain local.
pub(super) fn is_two_level_local_read(expr: &Expr) -> bool {
    two_level_root(expr).is_some()
}

/// Returns `$root` for a `$root[...][...]` expression.
fn two_level_root(expr: &Expr) -> Option<&str> {
    let ExprKind::ArrayAccess { array, .. } = &expr.kind else { return None };
    let ExprKind::ArrayAccess { array: root, .. } = &array.kind else { return None };
    match &root.kind {
        ExprKind::Variable(name) => Some(name),
        _ => None,
    }
}

/// Returns whether `value` is an array literal whose every element is itself an array literal
/// with no spread, so the root's rows are created by this statement.
fn literal_of_row_literals(value: &Expr) -> bool {
    let ExprKind::ArrayLiteral(rows) = &value.kind else { return false };
    rows.iter().all(|row| match &row.kind {
        ExprKind::ArrayLiteral(items) => items
            .iter()
            .all(|item| !matches!(item.kind, ExprKind::Spread(_) | ExprKind::ArrayLiteral(_))),
        _ => false,
    })
}
