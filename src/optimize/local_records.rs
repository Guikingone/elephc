//! Purpose:
//! Replaces a local record — `$u = ["id" => $r, "age" => 33]`, then read and written only
//! through literal keys — by one plain local per key, so each field keeps its own scalar type
//! instead of a boxed hash entry, and the hash is never built.
//!
//! Called from:
//! - `crate::pipeline` after `split_foreach_webs`, before integer-range analysis and type
//!   checking, only when EIR optimizations are enabled.
//!
//! Key details:
//! - The record must never be used as a whole: no copy, call argument, `count()`, `foreach`,
//!   dump, comparison or return. Every mention is `$u[K]` with a literal key `K` the record holds,
//!   a write `$u[K] = v` / `$u[K] op= v` to such a key, or a whole assignment of an associative
//!   literal with exactly the same key set. A field read is then the field's current value and a
//!   field write the element's new value, which is all PHP can observe.
//! - Every mention lies in one statement list, at or after the first whole assignment, so each
//!   field read runs after a store; no "Undefined variable" or "Undefined array key" warning can
//!   differ. `goto` is refused with the other body-wide constructs.
//! - Every value a field receives is syntactically scalar (`scalar_value`): a literal, an
//!   operator whose PHP result is always a scalar, a cast to a scalar, or a local that only ever
//!   holds scalars. No field can hold an object or an array, so no destructor or reference can
//!   observe when an old element value is dropped.
//! - A whole reassignment evaluates every element before storing any of them, as building the
//!   literal does: elements that are not plain literals, locals or field reads go through
//!   temporaries first, so a throwing element or one that reads another field sees the record
//!   exactly as PHP's evaluation of the literal would.
//! - A field directly used as a call argument (a by-reference parameter could alias it), inside
//!   an expression assignment, a nested write, a push, `list()` or a reference is refused, as is
//!   any scope with references, `global`/`static`, closures, `eval`, includes, scope
//!   introspection, `$GLOBALS` or `goto`. The checks read the statements' `Debug` text, so they
//!   can only refuse too often, never too rarely; afterwards the rewritten list must not mention
//!   the record at all.
//! - Fresh names carry [`RECORD_SUFFIX`]; diagnostics map them back to the record's PHP name
//!   through `crate::optimize::source_variable_name`.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::magic_constants::walker::{walk_program, Pass};
use crate::parser::ast::{BinOp, CastType, Expr, ExprKind, MagicConstant, Program, Stmt, StmtKind, TypeExpr};
use crate::span::Span;

/// Suffix of a scalarized record's field and temporary names.
pub(crate) const RECORD_SUFFIX: &str = "__elephc_rec";

/// Body-wide constructs that could reach a record other than through its literal-key elements.
const BLOCKING_BODY_TEXT: &[&str] = &[
    "Closure {", "IncludeValue", "Include {", "IncludeOnceGuard", "Global {", "StaticVar",
    "RefAssign", "Reference(", "value_by_ref: true", "Goto(", "GotoLabel(", "Runtime(",
    "\"eval\"", "compact", "extract", "get_defined_vars", "parse_str", "GLOBALS", "func_get_arg",
    "Yield", "__elephc_rec",
];

/// Superglobals are visible in every scope.
const SUPERGLOBALS: &[&str] = &[
    "GLOBALS", "_GET", "_POST", "_COOKIE", "_FILES", "_ENV", "_REQUEST", "_SERVER", "_SESSION",
];

/// Scalarizes qualifying local records of the program and of its function bodies.
pub fn scalarize_local_records(program: Program) -> Program {
    let program_text = format!("{program:?}");
    let callees = Callees::collect(&program);
    CALLEES.with(|slot| *slot.borrow_mut() = Some(callees));
    // Top-level locals are globals: another function's `global $u` or `$GLOBALS` reads them.
    let top_level_shared = program_text.contains("Global {") || program_text.contains("GLOBALS");
    let externs = collect_extern_globals(&program);
    let program = if top_level_shared { program } else { scalarize_scope(program, &[], &externs) };
    let program = program.into_iter().map(|stmt| scalarize_function_decls(stmt, &externs)).collect();
    CALLEES.with(|slot| *slot.borrow_mut() = None);
    program
}

/// Collects `extern global` names declared at the top level or inside braced namespaces.
fn collect_extern_globals(stmts: &[Stmt]) -> Vec<String> {
    stmts.iter().flat_map(|stmt| match &stmt.kind {
        StmtKind::ExternGlobalDecl { name, .. } => vec![name.clone()],
        StmtKind::NamespaceBlock { body, .. } => collect_extern_globals(body),
        _ => Vec::new(),
    }).collect()
}

/// Recurses into top-level function declarations (also inside braced namespaces).
fn scalarize_function_decls(mut stmt: Stmt, externs: &[String]) -> Stmt {
    match &mut stmt.kind {
        StmtKind::FunctionDecl { params, variadic, body, .. } => {
            if variadic.is_none() {
                let taken = std::mem::take(body);
                *body = scalarize_scope(taken, params, externs);
            }
        }
        StmtKind::NamespaceBlock { body, .. } => {
            let taken = std::mem::take(body);
            *body = taken.into_iter().map(|stmt| scalarize_function_decls(stmt, externs)).collect();
        }
        _ => {}
    }
    stmt
}

type Params = [(String, Option<TypeExpr>, Option<Expr>, bool)];

/// Scalarizes the qualifying records of one variable scope.
fn scalarize_scope(body: Vec<Stmt>, params: &Params, externs: &[String]) -> Vec<Stmt> {
    let texts: Vec<String> = body.iter()
        .filter(|stmt| !is_declaration(stmt))
        .map(|stmt| format!("{stmt:?}"))
        .collect();
    if texts.iter().any(|text| BLOCKING_BODY_TEXT.iter().any(|blocked| text.contains(blocked))) {
        return body;
    }
    let mut names = Vec::new();
    collect_record_candidates(&body, &mut names);
    names.sort();
    names.dedup();
    names.retain(|name| {
        name != "this" && !SUPERGLOBALS.contains(&name.as_str()) && !externs.contains(name)
            && !params.iter().any(|param| &param.0 == name)
    });
    if names.is_empty() {
        return body;
    }
    let mut next_field = 0usize;
    let mut body = body;
    for name in names {
        // A field read counts as scalar: every value the record's fields receive is checked.
        let scalars = scalar_locals(&body, params, &name);
        let quoted = format!("{name:?}");
        let total: usize = body.iter()
            .filter(|stmt| !is_declaration(stmt))
            .map(|stmt| format!("{stmt:?}").matches(&quoted).count())
            .sum();
        let record = Record { name: &name, quoted: &quoted, total, scalars: &scalars };
        let mut candidate = body.clone();
        if rewrite_first_list(&mut candidate, &record, &mut next_field) {
            body = candidate;
        }
    }
    body
}

/// Excludes nested declarations, whose bodies are separate scopes.
fn is_declaration(stmt: &Stmt) -> bool {
    matches!(stmt.kind, StmtKind::FunctionDecl { .. } | StmtKind::ClassDecl { .. }
        | StmtKind::EnumDecl { .. } | StmtKind::InterfaceDecl { .. } | StmtKind::TraitDecl { .. }
        | StmtKind::PackedClassDecl { .. } | StmtKind::ExternFunctionDecl { .. }
        | StmtKind::ExternClassDecl { .. } | StmtKind::ExternGlobalDecl { .. }
        | StmtKind::FunctionVariantGroup { .. } | StmtKind::FunctionVariantMark { .. })
}

/// Collects every local a statement of the scope assigns an associative literal to.
fn collect_record_candidates(stmts: &[Stmt], out: &mut Vec<String>) {
    for stmt in stmts {
        if let StmtKind::Assign { name, value } = &stmt.kind {
            if matches!(value.kind, ExprKind::ArrayLiteralAssoc(_)) {
                out.push(name.clone());
            }
        }
        if !is_declaration(stmt) {
            for list in child_lists(stmt) {
                collect_record_candidates(list, out);
            }
        }
    }
}

/// Returns the statement lists directly nested in `stmt` that run in the same scope.
fn child_lists(stmt: &Stmt) -> Vec<&Vec<Stmt>> {
    match &stmt.kind {
        StmtKind::If { then_body, elseif_clauses, else_body, .. } => {
            let mut lists = vec![then_body];
            lists.extend(elseif_clauses.iter().map(|(_, body)| body));
            lists.extend(else_body.iter());
            lists
        }
        StmtKind::IfDef { then_body, else_body, .. } => {
            let mut lists = vec![then_body];
            lists.extend(else_body.iter());
            lists
        }
        StmtKind::While { body, .. } | StmtKind::DoWhile { body, .. } | StmtKind::For { body, .. }
        | StmtKind::Foreach { body, .. } | StmtKind::Synthetic(body) => vec![body],
        StmtKind::Switch { cases, default, .. } => {
            let mut lists: Vec<&Vec<Stmt>> = cases.iter().map(|(_, body)| body).collect();
            lists.extend(default.iter());
            lists
        }
        StmtKind::Try { try_body, catches, finally_body } => {
            let mut lists = vec![try_body];
            lists.extend(catches.iter().map(|catch| &catch.body));
            lists.extend(finally_body.iter());
            lists
        }
        _ => Vec::new(),
    }
}

/// Mutable form of [`child_lists`].
fn child_lists_mut(stmt: &mut Stmt) -> Vec<&mut Vec<Stmt>> {
    match &mut stmt.kind {
        StmtKind::If { then_body, elseif_clauses, else_body, .. } => {
            let mut lists = vec![then_body];
            lists.extend(elseif_clauses.iter_mut().map(|(_, body)| body));
            lists.extend(else_body.iter_mut());
            lists
        }
        StmtKind::IfDef { then_body, else_body, .. } => {
            let mut lists = vec![then_body];
            lists.extend(else_body.iter_mut());
            lists
        }
        StmtKind::While { body, .. } | StmtKind::DoWhile { body, .. } | StmtKind::For { body, .. }
        | StmtKind::Foreach { body, .. } | StmtKind::Synthetic(body) => vec![body],
        StmtKind::Switch { cases, default, .. } => {
            let mut lists: Vec<&mut Vec<Stmt>> = cases.iter_mut().map(|(_, body)| body).collect();
            lists.extend(default.iter_mut());
            lists
        }
        StmtKind::Try { try_body, catches, finally_body } => {
            let mut lists = vec![try_body];
            lists.extend(catches.iter_mut().map(|catch| &mut catch.body));
            lists.extend(finally_body.iter_mut());
            lists
        }
        _ => Vec::new(),
    }
}

/// One record under consideration.
struct Record<'a> {
    name: &'a str,
    /// The name as its `Debug` text quotes it.
    quoted: &'a str,
    /// How often the scope's statement texts mention the quoted name.
    total: usize,
    /// Locals that only ever hold scalars.
    scalars: &'a HashSet<String>,
}

/// Finds the statement list whose first whole literal assignment of the record is followed by
/// every mention of it, and rewrites that tail. Returns whether it did.
fn rewrite_first_list(stmts: &mut Vec<Stmt>, record: &Record<'_>, next_field: &mut usize) -> bool {
    let defining = stmts.iter().position(|stmt| matches!(&stmt.kind,
        StmtKind::Assign { name, value } if name == record.name
            && matches!(value.kind, ExprKind::ArrayLiteralAssoc(_))));
    if let Some(index) = defining {
        // Nested declarations are separate scopes: they neither count as mentions nor get
        // rewritten (`rewrite_tail` refuses a tail whose declarations mention the name).
        let tail_mentions: usize = stmts[index..].iter()
            .filter(|stmt| !is_declaration(stmt))
            .map(|stmt| format!("{stmt:?}").matches(record.quoted).count())
            .sum();
        if tail_mentions != record.total {
            return false;
        }
        let tail: Vec<Stmt> = stmts[index..].to_vec();
        let Some(rewritten) = rewrite_tail(tail, record, next_field) else { return false };
        stmts.truncate(index);
        stmts.extend(rewritten);
        return true;
    }
    for stmt in stmts.iter_mut() {
        if is_declaration(stmt) {
            continue;
        }
        for list in child_lists_mut(stmt) {
            if rewrite_first_list(list, record, next_field) {
                return true;
            }
        }
    }
    false
}

/// A canonical PHP array key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Key {
    Int(i64),
    Str(String),
}

/// Returns the canonical key of a literal key expression, as PHP normalizes it.
fn literal_key(expr: &Expr) -> Option<Key> {
    match &expr.kind {
        ExprKind::IntLiteral(value) => Some(Key::Int(*value)),
        ExprKind::StringLiteral(value) => Some(match canonical_int_string(value) {
            Some(int) => Key::Int(int),
            None => Key::Str(value.clone()),
        }),
        _ => None,
    }
}

/// Returns the integer a decimal-integer string key converts to, as PHP's array keys do.
fn canonical_int_string(value: &str) -> Option<i64> {
    let digits = value.strip_prefix('-').unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit())
        || (digits.len() > 1 && digits.starts_with('0')) || value == "-0"
    {
        return None;
    }
    value.parse::<i64>().ok()
}

/// Returns the key set of an associative literal with literal, distinct keys.
fn literal_key_set(value: &Expr) -> Option<Vec<(Key, &Expr, Span)>> {
    let ExprKind::ArrayLiteralAssoc(pairs) = &value.kind else { return None };
    let mut seen = HashSet::new();
    let mut keys = Vec::new();
    for (key, element) in pairs {
        let canonical = literal_key(key)?;
        if !seen.insert(canonical.clone()) {
            return None;
        }
        keys.push((canonical, element, key.span));
    }
    (!keys.is_empty()).then_some(keys)
}

/// Validates every mention of the record in `tail` and rewrites it, or returns `None`.
fn rewrite_tail(tail: Vec<Stmt>, record: &Record<'_>, next_field: &mut usize) -> Option<Vec<Stmt>> {
    let StmtKind::Assign { value, .. } = &tail[0].kind else { return None };
    let keys: BTreeSet<Key> = literal_key_set(value)?.into_iter().map(|(key, _, _)| key).collect();
    if format!("{value:?}").contains(record.quoted) {
        return None;
    }
    let text = format!("{tail:?}");
    let element = format!("Expr {{ kind: ArrayAccess {{ array: Expr {{ kind: Variable({})", record.quoted);
    if unproven_call_args(&tail, &text).iter().any(|arg| passes(arg, &element)) {
        return None;
    }
    // A field read is only ever consumed as a value: never indexed, dereferenced, called or
    // iterated, where the local it becomes would take another access path than the element.
    if RECEIVER_SLOTS.iter().any(|slot| text.contains(&format!("{slot}: {element}"))) {
        return None;
    }
    let mut valid = true;
    crate::int_range::scan::walk_stmts(&tail, true, &mut |node| {
        if let crate::int_range::scan::Node::Stmt(stmt) = node {
            if is_declaration(stmt) && format!("{stmt:?}").contains(record.quoted) {
                valid = false;
            }
        }
        if let crate::int_range::scan::Node::Expr(expr) = node {
            if matches!(expr.kind, ExprKind::Closure { .. }) && format!("{expr:?}").contains(record.quoted) {
                valid = false;
            }
        }
    });
    crate::int_range::scan::walk_stmts(&tail, false, &mut |node| match node {
        crate::int_range::scan::Node::Stmt(stmt) => valid &= stmt_is_valid(stmt, record, &keys),
        crate::int_range::scan::Node::Expr(expr) => valid &= expr_is_valid(expr, record, &keys),
    });
    if !valid {
        return None;
    }
    let mut fields = HashMap::new();
    for key in &keys {
        fields.insert(key.clone(), format!("{}{RECORD_SUFFIX}{}", record.name, *next_field));
        *next_field += 1;
    }
    let pass = RecordRewrite { record: record.name, fields, next_temp: std::cell::Cell::new(*next_field) };
    let mut pass = pass;
    let rewritten = walk_program(tail, &mut pass);
    *next_field = pass.next_temp.get();
    if format!("{rewritten:?}").contains(record.quoted) {
        return None;
    }
    Some(rewritten)
}

/// Checks one statement of the tail: whole assignments and element writes of the record must
/// have the recognized shapes, and the record must not appear in any other writing statement.
fn stmt_is_valid(stmt: &Stmt, record: &Record<'_>, keys: &BTreeSet<Key>) -> bool {
    match &stmt.kind {
        StmtKind::Assign { name, value } if name == record.name => {
            literal_key_set(value).is_some_and(|pairs| {
                pairs.len() == keys.len()
                    && pairs.iter().all(|(key, element, _)| {
                        keys.contains(key) && scalar_value(element, record.scalars, record.name)
                    })
            })
        }
        StmtKind::ArrayAssign { array, index, value } if array == record.name => {
            literal_key(index).is_some_and(|key| keys.contains(&key))
                && scalar_value(value, record.scalars, record.name)
        }
        StmtKind::NestedArrayAssign { .. } | StmtKind::ArrayPush { .. } | StmtKind::ListUnpack { .. }
        | StmtKind::TypedAssign { .. } | StmtKind::Foreach { .. } => {
            let text = match &stmt.kind {
                StmtKind::Foreach { key_var, value_var, .. } => format!("{key_var:?} {value_var:?}"),
                _ => format!("{stmt:?}"),
            };
            !text.contains(record.quoted)
        }
        _ => true,
    }
}

/// Checks one expression of the tail: every element access of the record names a key it holds,
/// and no expression assignment (an increment desugaring, `$x = $u[K] = v`) touches it.
fn expr_is_valid(expr: &Expr, record: &Record<'_>, keys: &BTreeSet<Key>) -> bool {
    match &expr.kind {
        ExprKind::ArrayAccess { array, index }
            if matches!(&array.kind, ExprKind::Variable(name) if name == record.name) =>
        {
            literal_key(index).is_some_and(|key| keys.contains(&key))
        }
        // A local's own (compound) assignment may READ fields in its value, which the walk
        // validates on its own; the record must not be its target or appear anywhere else.
        ExprKind::Assignment { target, result_target, prelude, conditional_value_temp, .. } => {
            matches!(&target.kind, ExprKind::Variable(name) if name != record.name)
                && !format!("{result_target:?}{prelude:?}{conditional_value_temp:?}").contains(record.quoted)
        }
        _ => true,
    }
}

/// Returns whether `expr` always yields a scalar (or throws): its value can never be an object
/// or an array, so no destructor or reference can observe when a field drops it.
fn scalar_value(expr: &Expr, scalars: &HashSet<String>, record: &str) -> bool {
    match &expr.kind {
        ExprKind::IntLiteral(_) | ExprKind::FloatLiteral(_) | ExprKind::StringLiteral(_)
        | ExprKind::BoolLiteral(_) | ExprKind::Null => true,
        ExprKind::Variable(name) | ExprKind::PreIncrement(name) | ExprKind::PostIncrement(name)
        | ExprKind::PreDecrement(name) | ExprKind::PostDecrement(name) => scalars.contains(name),
        ExprKind::ArrayAccess { array, index } => {
            matches!(&array.kind, ExprKind::Variable(name) if name == record)
                && literal_key(index).is_some()
        }
        // Concatenation, comparisons and logical operators always yield a string, bool or int.
        ExprKind::BinaryOp {
            op: BinOp::Concat | BinOp::Eq | BinOp::NotEq | BinOp::StrictEq | BinOp::StrictNotEq
                | BinOp::Lt | BinOp::Gt | BinOp::LtEq | BinOp::GtEq | BinOp::Spaceship
                | BinOp::And | BinOp::Or | BinOp::Xor,
            ..
        } | ExprKind::Not(_) => true,
        // Arithmetic and bitwise operators can yield an object (GMP operator overloading) or an
        // array (`+` is the array union), so they are scalar only over scalar operands.
        ExprKind::BinaryOp { left, right, .. } => {
            scalar_value(left, scalars, record) && scalar_value(right, scalars, record)
        }
        ExprKind::Negate(inner) | ExprKind::BitNot(inner) => scalar_value(inner, scalars, record),
        ExprKind::Cast { target, .. } => {
            matches!(target, CastType::Int | CastType::Float | CastType::String | CastType::Bool)
        }
        ExprKind::NullCoalesce { value, default } | ExprKind::ShortTernary { value, default } => {
            scalar_value(value, scalars, record) && scalar_value(default, scalars, record)
        }
        ExprKind::Ternary { then_expr, else_expr, .. } => {
            scalar_value(then_expr, scalars, record) && scalar_value(else_expr, scalars, record)
        }
        _ => false,
    }
}

/// Returns the locals of the scope that only ever hold scalars: every binding is a plain
/// assignment (or a `foreach` key) of a scalar value, and the local is never handed to a call
/// directly (a by-reference parameter could store anything into it) nor bound any other way.
fn scalar_locals(body: &[Stmt], params: &Params, record: &str) -> HashSet<String> {
    let mut assigned: HashMap<String, Vec<Expr>> = HashMap::new();
    let mut other_bound: HashSet<String> = HashSet::new();
    let mut texts = String::new();
    crate::int_range::scan::walk_stmts(body, false, &mut |node| match node {
        crate::int_range::scan::Node::Stmt(stmt) => match &stmt.kind {
            StmtKind::Assign { name, value } => {
                assigned.entry(name.clone()).or_default().push(value.clone());
            }
            StmtKind::Foreach { value_var, .. } => {
                other_bound.insert(value_var.clone());
            }
            StmtKind::ListUnpack { vars, .. } => other_bound.extend(vars.iter().cloned()),
            StmtKind::TypedAssign { name, .. } | StmtKind::ArrayAssign { array: name, .. }
            | StmtKind::ArrayPush { array: name, .. } => {
                other_bound.insert(name.clone());
            }
            StmtKind::Try { catches, .. } => {
                other_bound.extend(catches.iter().filter_map(|catch| catch.variable.clone()));
            }
            StmtKind::NestedArrayAssign { .. } => texts.push_str(&format!("{stmt:?}")),
            _ => {}
        },
        crate::int_range::scan::Node::Expr(expr) => {
            // `$x op= v` and `$x = v` in expression position: `x` receives `value`, and an
            // assignment result target receives the same value.
            if let ExprKind::Assignment { target, value, result_target, conditional_value_temp, .. } = &expr.kind {
                let ExprKind::Variable(name) = &target.kind else {
                    texts.push_str(&format!("{expr:?}"));
                    return;
                };
                assigned.entry(name.clone()).or_default().push((**value).clone());
                match result_target.as_deref().map(|result| &result.kind) {
                    None => {}
                    Some(ExprKind::Variable(result)) => {
                        assigned.entry(result.clone()).or_default().push((**value).clone());
                    }
                    Some(_) => texts.push_str(&format!("{result_target:?}")),
                }
                other_bound.extend(conditional_value_temp.iter().cloned());
            }
        }
    });
    let body_text = format!("{body:?}");
    let call_args = unproven_call_args(body, &body_text);
    let mut scalars: HashSet<String> = HashSet::new();
    let typed_params = params.iter()
        .filter(|(_, ty, _, by_ref)| !by_ref && ty.as_ref().is_some_and(scalar_type))
        .map(|(name, ..)| name);
    for name in assigned.keys().chain(typed_params) {
        let param = params.iter().find(|param| &param.0 == name);
        // A parameter qualifies only through its declared scalar type, and every later
        // assignment must keep it scalar (checked by the fixpoint below).
        if param.is_some_and(|(_, ty, _, by_ref)| *by_ref || !ty.as_ref().is_some_and(scalar_type))
            || other_bound.contains(name)
        {
            continue;
        }
        let quoted = format!("{name:?}");
        let variable = format!("Expr {{ kind: Variable({quoted})");
        if call_args.iter().any(|arg| passes(arg, &variable)) || texts.contains(&quoted) {
            continue;
        }
        scalars.insert(name.clone());
    }
    // Shrink to the greatest set whose every assigned value is scalar under the set itself.
    loop {
        let before = scalars.len();
        let current = scalars.clone();
        scalars.retain(|name| {
            assigned.get(name).is_none_or(|values| {
                values.iter().all(|value| scalar_value(value, &current, record))
            })
        });
        if scalars.len() == before {
            return scalars;
        }
    }
}

/// Returns whether a declared parameter type admits scalars only.
fn scalar_type(ty: &TypeExpr) -> bool {
    match ty {
        TypeExpr::Int | TypeExpr::Float | TypeExpr::Bool | TypeExpr::Str | TypeExpr::False => true,
        TypeExpr::Nullable(inner) => scalar_type(inner),
        _ => false,
    }
}

/// Rewrites the record's mentions into its field locals.
struct RecordRewrite<'a> {
    record: &'a str,
    fields: HashMap<Key, String>,
    /// Next fresh suffix for whole-assignment temporaries.
    next_temp: std::cell::Cell<usize>,
}

impl RecordRewrite<'_> {
    fn field_for(&self, index: &Expr) -> Option<&String> {
        literal_key(index).and_then(|key| self.fields.get(&key))
    }

    fn fresh_temp(&self) -> String {
        let index = self.next_temp.get();
        self.next_temp.set(index + 1);
        format!("{}{RECORD_SUFFIX}{index}", self.record)
    }

    /// Whether an element can be stored straight into its field: evaluating it cannot throw or
    /// read a field an earlier store of the same literal already replaced.
    fn stores_directly(&self, element: &Expr) -> bool {
        match &element.kind {
            ExprKind::IntLiteral(_) | ExprKind::FloatLiteral(_) | ExprKind::StringLiteral(_)
            | ExprKind::BoolLiteral(_) | ExprKind::Null => true,
            ExprKind::Variable(name) => !self.fields.values().any(|field| field == name),
            _ => false,
        }
    }
}

impl Pass for RecordRewrite<'_> {
    fn transform_magic(&self, _span: Span, mc: MagicConstant) -> ExprKind {
        ExprKind::MagicConstant(mc)
    }

    fn transform_expr(&self, expr: Expr) -> Expr {
        if let ExprKind::ArrayAccess { array, index } = &expr.kind {
            if matches!(&array.kind, ExprKind::Variable(name) if name == self.record) {
                if let Some(field) = self.field_for(index) {
                    return Expr::new(ExprKind::Variable(field.clone()), expr.span);
                }
            }
        }
        expr
    }

    fn transform_stmt(&self, stmt: Stmt) -> Stmt {
        // Generated statements keep the source profile of the statement they replace.
        let like = |kind: StmtKind, span: Span| Stmt {
            kind, span, source_mode: stmt.source_mode, strict_types: stmt.strict_types,
            attributes: Vec::new(),
        };
        match stmt.kind {
            StmtKind::ArrayAssign { array, index, value } if array == self.record => {
                match self.field_for(&index).cloned() {
                    Some(field) => like(StmtKind::Assign { name: field, value }, stmt.span),
                    None => like(StmtKind::ArrayAssign { array, index, value }, stmt.span),
                }
            }
            StmtKind::Assign { name, value } if name == self.record => {
                let ExprKind::ArrayLiteralAssoc(pairs) = value.kind else {
                    return like(StmtKind::Assign { name, value }, stmt.span);
                };
                let direct = pairs.iter().all(|(_, element)| self.stores_directly(element));
                let mut stores = Vec::new();
                let mut finals = Vec::new();
                for (key, element) in pairs {
                    let Some(field) = self.field_for(&key).cloned() else {
                        return like(StmtKind::Assign {
                            name, value: Expr::new(ExprKind::ArrayLiteralAssoc(Vec::new()), value.span),
                        }, stmt.span);
                    };
                    // Fields are declared `mixed`, the storage a hash element had: a field may
                    // change type from one write to the next exactly as the element could.
                    if direct {
                        stores.push(like(StmtKind::TypedAssign { type_expr: mixed(), name: field, value: element }, key.span));
                    } else {
                        let temp = self.fresh_temp();
                        let element_span = element.span;
                        stores.push(like(StmtKind::TypedAssign { type_expr: mixed(), name: temp.clone(), value: element }, element_span));
                        finals.push(like(StmtKind::TypedAssign {
                            type_expr: mixed(),
                            name: field,
                            value: Expr::new(ExprKind::Variable(temp), key.span),
                        }, key.span));
                    }
                }
                stores.extend(finals);
                like(StmtKind::Synthetic(stores), stmt.span)
            }
            kind => Stmt { kind, ..stmt },
        }
    }
}

/// Returns the text of every top-level element of every `args: [...]` list in a `Debug`
/// rendering: the expressions a call, a `new` or a method call receives directly.
fn direct_call_args(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut search = 0;
    while let Some(found) = text[search..].find("args: [") {
        let mut at = search + found + "args: [".len();
        search = at;
        let mut depth = 0usize;
        let mut start = at;
        let mut in_string = false;
        while at < bytes.len() {
            let byte = bytes[at];
            if in_string {
                if byte == b'\\' {
                    at += 1;
                } else if byte == b'"' {
                    in_string = false;
                }
            } else {
                match byte {
                    b'"' => in_string = true,
                    b'[' | b'{' | b'(' => depth += 1,
                    b']' | b'}' | b')' if depth == 0 => {
                        if at > start {
                            out.push(text[start..at].trim_start());
                        }
                        break;
                    }
                    b']' | b'}' | b')' => depth -= 1,
                    b',' if depth == 0 => {
                        out.push(text[start..at].trim_start());
                        start = at + 1;
                    }
                    _ => {}
                }
            }
            at += 1;
        }
    }
    out
}

thread_local! {
    /// The program's callee signatures while the pass runs.
    static CALLEES: std::cell::RefCell<Option<Callees>> = const { std::cell::RefCell::new(None) };
}

/// By-reference flags of every user function and constructor the program declares, by
/// lowercased short name (a name declared twice keeps every declaration).
#[derive(Default)]
struct Callees {
    functions: HashMap<String, Vec<ByRefFlags>>,
    /// Classes by lowercased short name: `None` when the constructor is not known statically
    /// (inherited, from a trait, or the class extends another).
    constructors: HashMap<String, Vec<Option<ByRefFlags>>>,
    /// Whether the program calls `class_alias`, so no constructor is known statically.
    aliased: bool,
}

/// Which positions of a signature bind by reference.
#[derive(Clone)]
struct ByRefFlags {
    params: Vec<bool>,
    variadic_by_ref: bool,
}

impl ByRefFlags {
    fn by_value_at(&self, position: usize) -> bool {
        match self.params.get(position) {
            Some(by_ref) => !by_ref,
            None => !self.variadic_by_ref,
        }
    }
}

impl Callees {
    fn collect(stmts: &[Stmt]) -> Self {
        let mut callees = Callees::default();
        let mut nested = Vec::new();
        crate::int_range::scan::walk_stmts(stmts, true, &mut |node| {
            if let crate::int_range::scan::Node::Stmt(stmt) = node {
                if matches!(stmt.kind, StmtKind::FunctionDecl { .. } | StmtKind::ClassDecl { .. }) {
                    nested.push(stmt.clone());
                }
            }
        });
        callees.visit(&nested);
        // A runtime alias can give a class a name no declaration carries.
        if format!("{stmts:?}").contains("class_alias") {
            callees.constructors.clear();
            callees.aliased = true;
        }
        callees
    }

    fn visit(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::FunctionDecl { name, params, variadic_by_ref, .. } => {
                    let short = name.rsplit('\\').next().unwrap_or(name).to_ascii_lowercase();
                    self.functions.entry(short).or_default().push(ByRefFlags {
                        params: params.iter().map(|param| param.3).collect(),
                        variadic_by_ref: *variadic_by_ref,
                    });
                }
                StmtKind::ClassDecl { name, extends, trait_uses, methods, .. } => {
                    let short = name.rsplit('\\').next().unwrap_or(name).to_ascii_lowercase();
                    let constructor = methods.iter().find(|method| method.name.eq_ignore_ascii_case("__construct"));
                    let flags = match constructor {
                        Some(method) => Some(ByRefFlags {
                            params: method.params.iter().map(|param| param.3).collect(),
                            variadic_by_ref: method.variadic_by_ref,
                        }),
                        // Without a constructor of its own, `new` passes nothing anywhere.
                        None if extends.is_none() && trait_uses.is_empty() => Some(ByRefFlags {
                            params: Vec::new(), variadic_by_ref: false,
                        }),
                        None => None,
                    };
                    let flags = if trait_uses.is_empty() { flags } else { None };
                    self.constructors.entry(short).or_default().push(flags);
                }
                StmtKind::NamespaceBlock { body, .. } => self.visit(body),
                _ => {}
            }
        }
    }

    /// Whether position `position` of a call to `name` binds by value.
    fn function_by_value(&self, name: &str, position: usize) -> bool {
        let short = name.rsplit('\\').next().unwrap_or(name).to_ascii_lowercase();
        match self.functions.get(&short) {
            Some(declarations) => declarations.iter().all(|flags| flags.by_value_at(position)),
            // Builtins whose PHP signature binds an output by reference although the contract
            // does not say so are never trusted.
            None if UNTRUSTED_BUILTINS.contains(&short.as_str()) => false,
            None => elephc_builtin_contract::lookup(&short).is_some_and(|contract| {
                match contract.params.get(position) {
                    Some(param) => !param.by_ref,
                    None => contract.variadic.is_none() || !contract.variadic_by_ref,
                }
            }),
        }
    }

    /// Whether position `position` of `new name(...)` binds by value.
    fn constructor_by_value(&self, name: &str, position: usize) -> bool {
        let short = name.rsplit('\\').next().unwrap_or(name).to_ascii_lowercase();
        !self.aliased && self.constructors.get(&short).is_some_and(|classes| {
            classes.iter().all(|flags| flags.as_ref().is_some_and(|flags| flags.by_value_at(position)))
        })
    }
}

/// Returns the `Debug` text of every direct call argument in `text` that is not proven to bind
/// by value: a plain function or `new` call whose callee is known, with no named or spread
/// argument, binds each position as its declaration says. Method calls and dynamic callees
/// stay unproven.
fn unproven_call_args<'t>(stmts: &[Stmt], text: &'t str) -> Vec<&'t str> {
    let mut proven: HashMap<String, usize> = HashMap::new();
    CALLEES.with(|slot| {
        let slot = slot.borrow();
        let Some(callees) = slot.as_ref() else { return };
        crate::int_range::scan::walk_stmts(stmts, false, &mut |node| {
            let crate::int_range::scan::Node::Expr(expr) = node else { return };
            let (args, by_value): (&Vec<Expr>, Box<dyn Fn(usize) -> bool>) = match &expr.kind {
                // Language constructs spelled as calls never bind a plain value.
                ExprKind::FunctionCall { name, .. }
                    if ["unset", "isset", "empty"].iter().any(|construct| {
                        name.as_str().rsplit('\\').next().is_some_and(|short| short.eq_ignore_ascii_case(construct))
                    }) => return,
                ExprKind::FunctionCall { name, args } => {
                    let name = name.as_str().to_string();
                    (args, Box::new(move |position| callees.function_by_value(&name, position)))
                }
                ExprKind::NewObject { class_name, args } => {
                    let name = class_name.as_str().to_string();
                    (args, Box::new(move |position| callees.constructor_by_value(&name, position)))
                }
                _ => return,
            };
            if args.iter().any(|arg| matches!(arg.kind, ExprKind::NamedArg { .. } | ExprKind::Spread(_))) {
                return;
            }
            for (position, arg) in args.iter().enumerate() {
                if by_value(position) {
                    *proven.entry(format!("{arg:?}")).or_default() += 1;
                }
            }
        });
    });
    direct_call_args(text).into_iter().filter(|arg| {
        match proven.get_mut(*arg) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            _ => true,
        }
    }).collect()
}

/// Builtins whose PHP signature binds an argument by reference where the builtin contract does
/// not record it; a direct argument to one of them is never proven by value.
const UNTRUSTED_BUILTINS: &[&str] = &[
    "sscanf", "fscanf", "array_multisort", "str_replace", "str_ireplace", "preg_replace",
    "preg_replace_callback", "preg_replace_callback_array", "preg_match", "preg_match_all",
    "exec", "system", "passthru", "is_callable", "stream_socket_client", "stream_socket_server",
    "getimagesize", "getimagesizefromstring", "similar_text", "settype", "parse_str",
    "mb_parse_str", "openssl_sign", "openssl_seal", "openssl_open", "headers_sent",
    "dns_get_record", "getmxrr", "fsockopen", "pfsockopen", "proc_open", "flock",
    "socket_getpeername", "socket_getsockname", "socket_recv", "socket_recvfrom", "msg_receive",
    "pcntl_wait", "pcntl_waitpid", "stream_select", "socket_select", "array_walk",
    "array_walk_recursive", "compact", "extract",
];

/// Returns whether a direct call argument's text passes `pattern` (a variable or a record
/// element): as the argument itself, or as the value of a named or spread argument.
fn passes(arg: &str, pattern: &str) -> bool {
    arg.starts_with(pattern)
        || ((arg.starts_with("Expr { kind: NamedArg") || arg.starts_with("Expr { kind: Spread"))
            && arg.contains(pattern))
}

/// The `mixed` declaration a scalarized field receives.
fn mixed() -> TypeExpr {
    TypeExpr::Named(crate::names::Name::unqualified("mixed"))
}

/// Expression slots whose operand is accessed through rather than consumed as a value.
const RECEIVER_SLOTS: &[&str] = &[
    "array", "object", "callee", "callable", "name_expr", "class_name", "property", "method",
];
