//! Purpose:
//! Answers a run-time include of a path the build never saw whose content is byte for byte that
//! of a compiled include unit: a cache file the program wrote again in another directory.
//!
//! Called from:
//! - `crate::pipeline::compile()`, once the include units are known.
//! - `crate::codegen::source_units::compiled_include`, which calls the function declared here.
//!
//! Key details:
//! - The answer is a PHP function built as AST: it hashes the file (SHA-256) and calls the unit
//!   compiled from the same bytes. A file with any other content throws `Error` asking for a
//!   rebuild; nothing is ever run that was not compiled from exactly those bytes.
//! - A file that reads `__DIR__` or `__FILE__` is left out, as its unit holds the compiled paths,
//!   unless it is relocatable (`crate::include_relocation`): then the path is bound first.
//! - `_once` is answered by the new path, not by the compiled file's guard.

use crate::parser::ast::{BinOp, Program, Stmt, TypeExpr};
use crate::synthetic_class::{
    e_array_assoc, e_assign, e_binop, e_bool, e_call, e_concat_all, e_index, e_int, e_new_fq,
    e_not, e_str, e_var, function, internal_declarations, s_expr, s_if, s_return, s_static, s_throw,
    t_int, t_mixed,
};
use sha2::{Digest, Sha256};

/// Name of the generated function, taking the path as written and the include flags.
pub(crate) const INCLUDE_TWIN_FUNCTION: &str = "__elephc_include_twin";

/// Flag asking the function only whether it answers a path: no unit runs, nothing is recorded.
pub(crate) const TWIN_PROBE: i64 = 8;
/// Flag asking the function only to remember a path the data reader answered.
pub(crate) const TWIN_RECORD: i64 = 16;

/// One unit answered by content.
struct Twin {
    hash: String,
    function: String,
    /// The class that guards the binding and the compiled path, for a relocatable unit.
    location: Option<(String, String)>,
}

/// Builds the function for `units`, or nothing when the program has no computed include or no
/// unit can be matched by content.
pub(crate) fn declarations(
    program: &[Stmt],
    units: &[crate::ir::IncludeUnit],
    listed: &[crate::build_include::ListedFile],
    defines: &crate::fast_hash::FastSet<String>,
) -> (Program, Vec<u8>) {
    // Relocated declarations read their location whether or not anything includes by content.
    let mut located = Vec::new();
    if crate::include_relocation::is_used() {
        located = internal_declarations(|| vec![crate::include_relocation::unit_file_function()]);
    }
    if !crate::no_interpreter::is_enabled() || !has_computed_include(program) {
        return (located, Vec::new());
    }
    let mut ordered: Vec<&crate::ir::IncludeUnit> = units.iter().collect();
    ordered.sort_by(|left, right| left.canonical_path.cmp(&right.canonical_path));
    let mut seen = crate::fast_hash::FastSet::default();
    let mut twins: Vec<Twin> = Vec::new();
    for unit in ordered {
        let Ok(content) = std::fs::read(&unit.canonical_path) else {
            continue;
        };
        let relocated = crate::include_relocation::class_of(&unit.canonical_path);
        if relocated.is_none() && reads_its_location(&content) {
            continue;
        }
        let key = format!("{:x}", Sha256::digest(&content));
        if seen.insert(key.clone()) {
            let location = relocated
                .map(|class| (class, unit.canonical_path.display().to_string()));
            twins.push(Twin { hash: key, function: unit.function.clone(), location });
        }
    }
    // A file that reads its location, or differs from the compiled one in its values, is answered
    // by the variant of its unit (`crate::include_templates`). Only files the application writes
    // again at run time get one: those a `[build] include` entry names.
    // Files of the same bytes share one unit: its variant is built from the file the unit's own
    // declarations come from, so a class it declares is the one the program holds.
    let mut shared = crate::fast_hash::FastSet::default();
    let rewritten: Vec<crate::ir::IncludeUnit> = units
        .iter()
        .filter(|unit| listed.iter().any(|file| file.path == unit.canonical_path))
        .filter(|unit| shared.insert(unit.function.as_str()))
        .map(|unit| {
            let owner = |candidate: &&crate::ir::IncludeUnit| {
                candidate.function == unit.function
                    && crate::opcache_preload_sources::unit_function_name(&candidate.canonical_path)
                        == unit.function
            };
            units.iter().find(owner).unwrap_or(unit).clone()
        })
        .collect();
    let written = crate::include_data_rules::written(program);
    let variants = crate::include_templates::variants(&rewritten, defines, &written);
    if twins.is_empty() && variants.table.is_empty() {
        return (located, Vec::new());
    }
    let mut declarations = located;
    declarations.extend(internal_declarations(|| vec![twin_function(&twins)]));
    declarations.extend(variants.declarations);
    (declarations, variants.table)
}

/// Whether the program includes a path it only knows when it runs.
fn has_computed_include(program: &[Stmt]) -> bool {
    use crate::parser::ast::visit::{walk_nodes, Node};
    use crate::parser::ast::{ExprKind, StmtKind};
    let mut found = false;
    walk_nodes(program, &mut |node| match node {
        // An include statement the resolver left for run time (`require $path;`).
        Node::Stmt(stmt) => {
            if let StmtKind::Include { path, .. } = &stmt.kind {
                found |= !matches!(path.kind, ExprKind::StringLiteral(_));
            }
        }
        Node::Expr(expr) => {
            if let ExprKind::FunctionCall { name, args } = &expr.kind {
                found |= name.as_str().trim_start_matches('\\') == crate::names::DYNAMIC_INCLUDE_FUNCTION
                    && !matches!(args.first().map(|arg| &arg.kind), Some(ExprKind::StringLiteral(_)));
            }
        }
    });
    found
}

/// Whether the source spells `__DIR__` or `__FILE__`, in any case.
fn reads_its_location(content: &[u8]) -> bool {
    let upper = content.to_ascii_uppercase();
    [b"__DIR__".as_slice(), b"__FILE__".as_slice()]
        .iter()
        .any(|magic| upper.windows(magic.len()).any(|window| window == *magic))
}

/// Binds the location of a relocatable unit to the path at hand, unless its class is already
/// declared: the declaring file is then the one that keeps the location.
fn bind_location(class: &str, compiled: &str) -> Stmt {
    let absent = |probe: &str| e_not(e_call(probe, vec![e_str(class), e_bool(false)]));
    s_if(
        e_binop(
            e_binop(absent("class_exists"), BinOp::And, absent("interface_exists")),
            BinOp::And,
            absent("trait_exists"),
        ),
        vec![s_expr(e_call(
            crate::include_relocation::UNIT_FILE_FUNCTION,
            vec![e_str(compiled), e_var("real")],
        ))],
        Vec::new(),
        None,
    )
}

/// ```php
/// function __elephc_include_twin(string $path, int $flags): mixed {
///     static $included = [];
///     $real = realpath($path);
///     if (($flags & 16) === 16) { $included[$real] = true; return true; }
///     if (($flags & 8) === 8) {
///         return (($flags & 1) === 1 && isset($included[$real]))
///             || isset(['<sha256>' => true][hash_file('sha256', $real)]);
///     }
///     if (($flags & 1) === 1 && isset($included[$real])) { return true; }
///     $key = hash_file('sha256', $real);
///     $included[$real] = true;
///     if ($key === '<sha256>') { return <unit>(); }
///     throw new \Error("Cannot include '" . $path . "': ...");
/// }
/// ```
fn twin_function(twins: &[Twin]) -> Stmt {
    let flag = |bit: i64| {
        e_binop(e_binop(e_var("flags"), BinOp::BitAnd, e_int(bit)), BinOp::StrictEq, e_int(bit))
    };
    let once = || {
        e_binop(flag(1), BinOp::And, e_call("isset", vec![e_index(e_var("included"), e_var("real"))]))
    };
    let hash = || e_call("hash_file", vec![e_str("sha256"), e_var("real")]);
    // Seeded with a key no hash equals: an empty literal has no key type.
    let known = e_array_assoc(
        std::iter::once((e_str(""), e_bool(true)))
            .chain(twins.iter().map(|twin| (e_str(&twin.hash), e_bool(true))))
            .collect(),
    );
    let mut body = vec![
        // Seeded with a key no `realpath()` returns: an empty literal has no key type.
        s_static("included", e_array_assoc(vec![(e_str(""), e_bool(true))])),
        s_expr(e_assign(e_var("real"), e_call("realpath", vec![e_var("path")]))),
        s_if(
            flag(TWIN_RECORD),
            vec![s_expr(e_assign(e_index(e_var("included"), e_var("real")), e_bool(true))), s_return(e_bool(true))],
            Vec::new(),
            None,
        ),
        s_if(
            flag(TWIN_PROBE),
            vec![
                s_expr(e_assign(e_var("known"), known)),
                s_return(e_binop(once(), BinOp::Or, e_call("isset", vec![e_index(e_var("known"), hash())]))),
            ],
            Vec::new(),
            None,
        ),
        s_if(once(), vec![s_return(e_bool(true))], Vec::new(), None),
        s_expr(e_assign(e_var("key"), hash())),
        s_expr(e_assign(e_index(e_var("included"), e_var("real")), e_bool(true))),
    ];
    body.extend(twins.iter().map(|twin| {
        let mut run = Vec::new();
        if let Some((class, compiled)) = &twin.location {
            run.push(bind_location(class, compiled));
        }
        run.push(s_return(e_call(&twin.function, Vec::new())));
        s_if(e_binop(e_var("key"), BinOp::StrictEq, e_str(&twin.hash)), run, Vec::new(), None)
    }));
    body.push(s_throw(e_new_fq(
        "Error",
        vec![e_concat_all(vec![
            e_str("Cannot include '"),
            e_var("path"),
            e_str("': its content is not one this build compiled; rebuild the application"),
        ])],
    )));
    function(INCLUDE_TWIN_FUNCTION)
        .param("path", TypeExpr::Str)
        .param("flags", t_int())
        .returns(t_mixed())
        .body(body)
        .build()
}
