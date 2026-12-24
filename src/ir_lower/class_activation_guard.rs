//! Purpose:
//! Guards the first use of a class whose declaring file php has not necessarily included yet.
//!
//! Called from:
//! - `crate::ir_lower::program` (installs the tracked names for one program).
//! - `crate::ir_lower::expr::lower_expr`, before `new X`, `X::m()` and `X::C` on a tracked class.
//!
//! Key details:
//! - A class an included file declares exists in the binary from the start, but php declares it
//!   only when that include runs (`StmtKind::ClassLikeActivate` raises the request-local cell
//!   `class_exists()` reads). A use ahead of the include is a class-not-found for php, which runs
//!   the registered autoloaders first: the guard is `if (!class_exists('X', false)) {
//!   __elephc_class_guard('X'); }`, one cell load and a branch on the hot path and a call into the
//!   shared cold helper on a miss.
//! - Only a no-interpreter program that names the autoload chain gets guards: the chain is what
//!   makes a miss recoverable, and a program without one never loads a class lazily.
//! - A class with no activation event (declared by the entry file, or by a file the compiler
//!   spliced in) is active from the start and is never guarded.
//! - Declaring a class-like first declares what it names, as php links it: parent, then traits,
//!   then interfaces, each through the autoloaders, ahead of its own activation event. The
//!   child is therefore never declared without them. A class bound while its file compiles
//!   is bound there only if its parent is declared already.

use std::cell::RefCell;
use std::rc::Rc;

use super::context::LoweringContext;
use crate::fast_hash::{FastMap, FastSet};
use crate::ir::{BlockId, Terminator};
use crate::names::{php_symbol_key, Name};
use crate::parser::ast::{ClassLikeKind, Expr, ExprKind, Stmt, StmtKind, StaticReceiver};

/// Which `*_exists()` answers for a dependency; the guard helper's `$kind` argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DependencyKind {
    Class = 0,
    Interface = 1,
    Trait = 2,
}

/// The names a declaration links against, in the order php looks them up.
type Dependencies = FastMap<String, Vec<(String, DependencyKind)>>;

thread_local! {
    static TRACKED: RefCell<Option<Rc<FastSet<String>>>> = const { RefCell::new(None) };
    static DEPENDENCIES: RefCell<Option<Rc<Dependencies>>> = const { RefCell::new(None) };
}

/// Keeps the tracked names of one program installed, restoring the previous ones on drop.
pub(super) struct Installed(Option<Rc<FastSet<String>>>, Option<Rc<Dependencies>>);

/// Collects the lookup keys of every class and enum an activation event raises.
pub(super) fn install(program: &[Stmt]) -> Installed {
    let mut names: FastSet<String> = FastSet::default();
    crate::parser::ast::visit::walk_stmts(program, &mut |statement| {
        if let StmtKind::ClassLikeActivate { name, kind, .. } = &statement.kind {
            // PHP's `class_exists()` never answers an anonymous class's synthetic name: the
            // declaration travels with the enclosing file, so a use inside that file is always in
            // scope once the code runs. Guarding it sent Doctrine's `new class implements
            // ProxyClassNameResolver` to the autoloader for
            // `Doctrine\Persistence\Mapping\class@anonymous#12` and threw "Class not found".
            if matches!(kind, ClassLikeKind::Class | ClassLikeKind::Enum)
                && !crate::parser::is_anonymous_class_name(name)
            {
                names.insert(php_symbol_key(name.trim_start_matches('\\')));
            }
        }
    });
    let tracked = (!names.is_empty()).then(|| Rc::new(names));
    let dependencies = collect_dependencies(program);
    let dependencies = (!dependencies.is_empty()).then(|| Rc::new(dependencies));
    Installed(
        TRACKED.with(|slot| slot.replace(tracked)),
        DEPENDENCIES.with(|slot| slot.replace(dependencies)),
    )
}

/// Maps each declaration to the parent, traits and interfaces it names that an activation
/// event raises. A name no event raises is declared from the start and needs no load.
fn collect_dependencies(program: &[Stmt]) -> Dependencies {
    let mut activated: FastSet<String> = FastSet::default();
    crate::parser::ast::visit::walk_stmts(program, &mut |statement| {
        if let StmtKind::ClassLikeActivate { name, .. } = &statement.kind {
            activated.insert(php_symbol_key(name.trim_start_matches('\\')));
        }
    });
    let mut dependencies = Dependencies::default();
    if activated.is_empty() {
        return dependencies;
    }
    crate::parser::ast::visit::walk_stmts(program, &mut |statement| {
        let Some((name, named)) = declared_dependencies(statement) else {
            return;
        };
        let named: Vec<(String, DependencyKind)> = named
            .into_iter()
            .map(|(name, kind)| (name.to_string(), kind))
            .filter(|(name, _)| activated.contains(&php_symbol_key(name)))
            .collect();
        if !named.is_empty() {
            dependencies.insert(php_symbol_key(name.trim_start_matches('\\')), named);
        }
    });
    dependencies
}

/// The name a class-like declaration declares, and the parent, traits and interfaces it names
/// in the order php looks them up.
pub(crate) fn declared_dependencies(statement: &Stmt) -> Option<(&str, Vec<(&str, DependencyKind)>)> {
    let (name, parent, traits, interfaces) = match &statement.kind {
        StmtKind::ClassDecl { name, extends, implements, trait_uses, .. } => {
            (name, extends.as_ref(), Some(trait_uses), implements.as_slice())
        }
        StmtKind::EnumDecl { name, implements, trait_uses, .. } => {
            (name, None, Some(trait_uses), implements.as_slice())
        }
        StmtKind::InterfaceDecl { name, extends, .. } => (name, None, None, extends.as_slice()),
        StmtKind::TraitDecl { name, trait_uses, .. } => (name, None, Some(trait_uses), &[][..]),
        _ => return None,
    };
    let traits = traits.into_iter().flatten().flat_map(|used| used.trait_names.iter());
    let named = parent
        .into_iter()
        .map(|name| (name, DependencyKind::Class))
        .chain(traits.map(|name| (name, DependencyKind::Trait)))
        .chain(interfaces.iter().map(|name| (name, DependencyKind::Interface)))
        .map(|(name, kind)| (name.as_str().trim_start_matches('\\'), kind))
        .collect();
    Some((name.as_str(), named))
}

/// Emits, ahead of the declaration of `name`, the load of every name it links against that
/// is not declared yet: `__elephc_class_guard('P', kind)`, which runs the autoloaders and
/// throws php's `... not found` Error when they leave the name undeclared.
pub(super) fn load_dependencies(ctx: &mut LoweringContext<'_, '_>, name: &str, span: crate::span::Span) {
    let dependencies = DEPENDENCIES.with(|slot| slot.borrow().clone());
    let Some(named) = dependencies
        .as_ref()
        .and_then(|all| all.get(&php_symbol_key(name.trim_start_matches('\\'))))
    else {
        return;
    };
    if !ctx.module_declares_function(GUARD_HELPER_NAME) {
        return;
    }
    for (dependency, kind) in named {
        let args = vec![
            Expr::new(ExprKind::StringLiteral(dependency.clone()), span),
            Expr::new(ExprKind::IntLiteral(*kind as i64), span),
        ];
        let call = Stmt::new(
            StmtKind::ExprStmt(Expr::new(
                ExprKind::FunctionCall { name: Name::unqualified(GUARD_HELPER_NAME), args },
                span,
            )),
            span,
        );
        super::stmt::lower_stmt(ctx, &call);
    }
}

/// Branches around the event that binds `name` while its file compiles: php binds a class early
/// only when its parent is already declared. Returns the block that follows the event, where the
/// caller jumps after it, or `None` when the class has no parent to wait for.
pub(super) fn skip_unless_declared(ctx: &mut LoweringContext<'_, '_>, name: &str) -> Option<BlockId> {
    let dependencies = DEPENDENCIES.with(|slot| slot.borrow().clone())?;
    let (parent, _) = dependencies
        .get(&php_symbol_key(name.trim_start_matches('\\')))?
        .iter()
        .find(|(_, kind)| *kind == DependencyKind::Class)?;
    let span = crate::span::Span::dummy();
    let declared = Expr::new(
        ExprKind::FunctionCall {
            name: Name::unqualified("class_exists"),
            args: vec![
                Expr::new(ExprKind::StringLiteral(parent.clone()), span),
                Expr::new(ExprKind::BoolLiteral(false), span),
            ],
        },
        span,
    );
    let declared = super::expr::lower_expr(ctx, &declared);
    let bind = ctx.builder.create_named_block("class.early.bind", Vec::new());
    let after = ctx.builder.create_named_block("class.early.after", Vec::new());
    ctx.builder.terminate(Terminator::CondBr {
        cond: declared.value,
        then_target: bind,
        then_args: Vec::new(),
        else_target: after,
        else_args: Vec::new(),
    });
    ctx.builder.position_at_end(bind);
    Some(after)
}

impl Drop for Installed {
    fn drop(&mut self) {
        let previous = self.0.take();
        TRACKED.with(|slot| *slot.borrow_mut() = previous);
        let previous = self.1.take();
        DEPENDENCIES.with(|slot| *slot.borrow_mut() = previous);
    }
}

/// Name of the shared cold helper (declared by `crate::backend_gap_prelude`).
pub(crate) const GUARD_HELPER_NAME: &str = crate::backend_gap_prelude::CLASS_GUARD_NAME;

/// Emits the guard for the class an expression is about to use, when that class is tracked.
pub(super) fn guard_class_use(ctx: &mut LoweringContext<'_, '_>, expr: &Expr) {
    if let Some(receiver) = dynamic_receiver(expr) {
        guard_dynamic_class_use(ctx, expr, receiver);
        return;
    }
    if let ExprKind::NewObject { class_name, .. } = &expr.kind {
        if crate::parser::is_anonymous_class_name(class_name.as_str()) {
            load_dependencies(ctx, class_name.as_str(), expr.span);
            return;
        }
    }
    let class_name = match &expr.kind {
        ExprKind::NewObject { class_name, .. } => class_name.as_str(),
        ExprKind::StaticMethodCall { receiver: StaticReceiver::Named(name), .. }
        | ExprKind::ScopedConstantAccess { receiver: StaticReceiver::Named(name), .. } => name.as_str(),
        _ => return,
    };
    let tracked = TRACKED.with(|slot| slot.borrow().clone());
    let Some(tracked) = tracked else { return };
    let key = php_symbol_key(class_name.trim_start_matches('\\'));
    if !tracked.contains(&key) {
        return;
    }
    if !ctx.module_declares_function(GUARD_HELPER_NAME) {
        return;
    }
    // The chain's own helpers probe by name; guarding inside them would recurse.
    if ctx.builder.function().name.to_ascii_lowercase().starts_with("__elephc_") {
        return;
    }
    let span = expr.span;
    let name_literal = || Expr::new(ExprKind::StringLiteral(class_name.trim_start_matches('\\').to_string()), span);
    let missing = Expr::new(
        ExprKind::Not(Box::new(Expr::new(
            ExprKind::FunctionCall {
                name: Name::unqualified("class_exists"),
                args: vec![name_literal(), Expr::new(ExprKind::BoolLiteral(false), span)],
            },
            span,
        ))),
        span,
    );
    let call = Stmt::new(
        StmtKind::ExprStmt(Expr::new(
            ExprKind::FunctionCall {
                name: Name::unqualified(GUARD_HELPER_NAME),
                args: vec![name_literal()],
            },
            span,
        )),
        span,
    );
    let guard = Stmt::new(
        StmtKind::If { condition: missing, then_body: vec![call], elseif_clauses: Vec::new(), else_body: None },
        span,
    );
    super::stmt::lower_stmt(ctx, &guard);
}

/// Name of the internal predicate `lower_expr` turns into `Op::ClassPending`.
pub(crate) const PENDING_PREDICATE_NAME: &str = "__elephc_class_pending";

/// The receiver expression of a use that names its class at run time (`new $c`, `$c::C`,
/// `$c::m()`), when it is a plain variable or `$this->property` that may be read twice.
fn dynamic_receiver(expr: &Expr) -> Option<&Expr> {
    let receiver: &Expr = match &expr.kind {
        ExprKind::NewDynamic { name_expr, .. } => name_expr,
        ExprKind::DynamicScopedConstantAccess { receiver, .. } => receiver,
        // The parser spells `$c::m(...)` as `call_user_func([$c, 'm'], ...)`.
        ExprKind::FunctionCall { name, args } if name.as_str().trim_start_matches('\\').eq_ignore_ascii_case("call_user_func") => {
            match args.first().map(|first| &first.kind) {
                Some(ExprKind::ArrayLiteral(pair)) if pair.len() == 2 => &pair[0],
                _ => return None,
            }
        }
        _ => return None,
    };
    let simple = match &receiver.kind {
        // Constant propagation turns `new $n` into a literal name, which still loads the class.
        ExprKind::Variable(_) | ExprKind::StringLiteral(_) => true,
        ExprKind::PropertyAccess { object, .. } => matches!(object.kind, ExprKind::This),
        _ => false,
    };
    simple.then_some(receiver)
}

/// Guards `new $c`, `$c::C` and `$c::m()`: `if (is_string($c) && __elephc_class_pending($c))
/// __elephc_class_guard($c);`. One hashed lookup on the hot path; the guard runs only for a name
/// whose file php has not included yet.
fn guard_dynamic_class_use(ctx: &mut LoweringContext<'_, '_>, expr: &Expr, receiver: &Expr) {
    // Not only tracked classes: a name no compiled class has is what php hands to every
    // registered loader, which may echo, throw, or `class_alias()` it onto a compiled class.
    if !ctx.module_declares_function(GUARD_HELPER_NAME) {
        return;
    }
    if ctx.builder.function().name.to_ascii_lowercase().starts_with("__elephc_") {
        return;
    }
    let span = expr.span;
    let call = |name: &str| {
        Expr::new(
            ExprKind::FunctionCall { name: Name::unqualified(name), args: vec![receiver.clone()] },
            span,
        )
    };
    let condition = Expr::new(
        ExprKind::BinaryOp {
            left: Box::new(call("is_string")),
            op: crate::parser::ast::BinOp::And,
            right: Box::new(call(PENDING_PREDICATE_NAME)),
        },
        span,
    );
    let guard_call = Stmt::new(StmtKind::ExprStmt(call(GUARD_HELPER_NAME)), span);
    let guard = Stmt::new(
        StmtKind::If { condition, then_body: vec![guard_call], elseif_clauses: Vec::new(), else_body: None },
        span,
    );
    super::stmt::lower_stmt(ctx, &guard);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::ast::{ClassLikeKind, Stmt, StmtKind};
    use crate::span::Span;

    /// Makes one class-activation event for a class a compiled file declares.
    fn activation(name: &str) -> Stmt {
        Stmt::new(
            StmtKind::ClassLikeActivate {
                name: name.to_string(),
                kind: ClassLikeKind::Class,
                source_path: std::path::PathBuf::new(),
                starts_inactive: true,
            },
            Span::dummy(),
        )
    }

    /// An anonymous class is never tracked, so `new class` inside its own file is not guarded
    /// by a `class_exists()` PHP would answer `false` for (the Doctrine proxy resolver bug).
    #[test]
    fn anonymous_classes_are_never_tracked_for_activation_guards() {
        let program = vec![
            activation("Doctrine\\Persistence\\Mapping\\AbstractClassMetadataFactory"),
            activation("Doctrine\\Persistence\\Mapping\\class@anonymous#12"),
        ];
        let _installed = install(&program);
        let tracked = TRACKED.with(|slot| slot.borrow().clone()).expect("the named class is tracked");
        assert!(tracked.contains(&php_symbol_key(
            "Doctrine\\Persistence\\Mapping\\AbstractClassMetadataFactory"
        )));
        assert!(!tracked.contains(&php_symbol_key(
            "Doctrine\\Persistence\\Mapping\\class@anonymous#12"
        )));
    }
}
