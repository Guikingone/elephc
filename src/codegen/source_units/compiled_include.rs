//! Native runtime `include`/`require` for a build without the interpreter.
//!
//! One shared routine, `__rt_compiled_include`, answers every runtime include in the program from a
//! table with one record per compiled source, so no include site carries code of its own and no
//! interpreter is linked. A record is `{path, length, guard cell, info}`:
//!
//! - `info == 0`: a declaration file the binary already carries (the compiler spliced it).
//!   Including it runs nothing and evaluates to `1`; an `_once` form that finds the guard raised
//!   answers `true`.
//! - `info == 1`: a source whose top level has effects the binary cannot replay from an include.
//!   The compiler already ran it at its static include site, so an `_once` form (or a discarded
//!   plain include of a compiler-included file) answers `true`; anything that needs it to run again
//!   is a fatal error naming the file.
//! - otherwise `info` is the address of a unit function (`__elephc_include_unit_*`) holding the
//!   file's top level, whose return value is the include's value.
//!
//! A path the table does not know may name a data file written after the build (a file that only
//! returns a literal), which a plain include reads; otherwise it is php's failed-open: two warnings and `false`, or for `require`
//! the stream warning and a NULL result, for which the include site throws php's catchable `Error`.
//!
//! Register contracts (a leaf of the include sites, not a C ABI):
//! - in: AArch64 `x1`/`x2` = path bytes/length, `x3` = flags; x86_64 `rax`/`rdx`/`rcx`;
//! - out: the include's value as an owned boxed `mixed` in the integer result register (null only
//!   for a failed `require`);
//! - flags: bit 0 `_once`, bit 1 `require`, bit 2 the value is discarded (a statement include).

use super::bridge::{emit_lookup, OnMatch};
use super::include_guard_symbol;
use crate::codegen::{
    abi,
    data_section::{DataSection, DataWord},
    emit::Emitter,
    emit_box_current_value_as_mixed,
    platform::Arch,
};
use crate::ir::{CompiledIncludeKind, Module};
use crate::types::PhpType;

/// Label of the shared runtime include routine.
pub(in crate::codegen) const COMPILED_INCLUDE: &str = "__rt_compiled_include";
const LOOKUP: &str = "__rt_compiled_include_lookup";
const FAILED: &str = "__rt_include_failed";
const REFUSED: &str = "__rt_include_refused";

/// Include flag bits shared with `lower_dynamic_include`.
pub(in crate::codegen) const FLAG_ONCE: i64 = 1;
pub(in crate::codegen) const FLAG_REQUIRED: i64 = 2;
pub(in crate::codegen) const FLAG_DISCARDED: i64 = 4;

const FRAME: usize = 80;
const PATH: usize = 8;
const LEN: usize = 16;
const FLAGS: usize = 24;
const CANON: usize = 32;
const CANON_LEN: usize = 40;
const RECORD_SLOT: usize = 48;
/// The include's flags as a data file's routine receives them.
const SITE_FLAGS: usize = 56;
/// Flag bit set on the include that first marked its file as included.
const NEWLY_MARKED: u32 = 256;
/// Bytes per table record: path pointer, path length, guard cell, info.
const RECORD: usize = 32;

/// The activation cells each declaration file raises when it is included: its interfaces' and
/// its probe-only classes' (the cells `__elephc_eval_source_activate` raises where an interpreter
/// is linked).
///
/// A declaration file whose classes the compiler took from a run-time-only include (an
/// `include_once` in a method body, as Symfony's dumped container writes for service classes) is
/// declared in the binary, but php declares it only when that include -- or the autoloader's --
/// runs. Answering the autoloader's include with `1` and raising nothing left
/// `interface_exists()` false after a successful autoload.
pub(super) fn declaration_activation_cells(
    module: &Module,
) -> crate::fast_hash::FastMap<std::path::PathBuf, Vec<String>> {
    let mut cells: crate::fast_hash::FastMap<std::path::PathBuf, Vec<String>> = Default::default();
    for (path, cell) in super::bridge::preincluded_interface_activation_cells(module) {
        cells.entry(path).or_default().push(cell);
    }
    let mut declared = module.declared_class_source_files.iter().collect::<Vec<_>>();
    declared.sort();
    for (name, file) in declared {
        let folded = name.trim_start_matches('\\').to_ascii_lowercase();
        if !module.deferred_class_loads.contains(&folded) {
            continue;
        }
        let declared = std::path::PathBuf::from(file);
        let declared = declared.canonicalize().unwrap_or(declared);
        if module.preincluded_sources.contains(&declared) {
            cells.entry(declared).or_default().push(super::bridge::deferred_class_symbol(&folded));
        }
    }
    cells
}

/// The function that runs each class file's file-scope code (`crate::autoload::lazy_init`), by the
/// file's canonical path. The first use of one of the classes calls it; an include of the file
/// does too, and whichever comes first runs the code.
fn file_scope_initializers(module: &Module) -> crate::fast_hash::FastMap<std::path::PathBuf, String> {
    let named = module
        .functions
        .iter()
        .filter_map(|function| {
            Some((crate::autoload::lazy_init::initialized_class(&function.name)?, function.name.as_str()))
        })
        .collect::<Vec<_>>();
    let mut initializers = crate::fast_hash::FastMap::default();
    if named.is_empty() {
        return initializers;
    }
    let files = module
        .declared_class_source_files
        .iter()
        .map(|(class, file)| (class.trim_start_matches('\\').to_ascii_lowercase(), file))
        .collect::<crate::fast_hash::FastMap<_, _>>();
    for (class, function) in named {
        let Some(file) = files.get(&class.to_ascii_lowercase()) else { continue };
        let path = std::path::PathBuf::from(file.as_str());
        let path = path.canonicalize().unwrap_or(path);
        // Any of the file's initializers runs its code once: the first by name keeps builds stable.
        let entry = initializers.entry(path).or_insert_with(|| function.to_string());
        if function < entry.as_str() {
            *entry = function.to_string();
        }
    }
    initializers
}

/// Emits the routine a declaration file's record runs in place of "evaluate to `1`": it raises
/// the file's activation cells, runs its file-scope code, then answers `1` like any declaration
/// file. It takes the record's unit slot, so the include routine's guard and `_once` handling stay
/// exactly a unit's.
fn emit_declaration_activation(
    emitter: &mut Emitter,
    data: &mut DataSection,
    index: usize,
    cells: &[String],
    initializer: Option<&str>,
) -> String {
    let label = format!("__rt_compiled_include_activate_{index}");
    emitter.blank();
    if emitter.target.arch == Arch::AArch64 { emitter.raw(".align 2"); }
    emitter.label_global(&label);
    abi::emit_frame_prologue(emitter, 16);
    for cell in cells {
        let cell = data.add_comm(cell.clone(), 8);
        crate::codegen::classlike_activation::emit_raise_cell_as(
            emitter, &cell, crate::codegen_support::runtime::ClassLikeRaise::Included,
        );
    }
    if let Some(function) = initializer {
        abi::emit_call_label(emitter, &crate::names::function_symbol(function)); // run the file-scope code, once per process or request
    }
    abi::emit_load_int_immediate(emitter, abi::int_result_reg(emitter), 1); // a declaration file evaluates to int 1
    emit_box_current_value_as_mixed(emitter, &PhpType::Int);
    abi::emit_frame_restore(emitter, 16);
    abi::emit_return(emitter);
    label
}

/// Whether an include of a compiled data file looks at the file again. php serves its cached
/// copy without looking when opcache is on and `opcache.validate_timestamps` is `0`.
fn revalidates_data_files() -> bool {
    let config = crate::opcache::runtime_cache::runtime_cache_config(
        crate::codegen::compile_php_version().version_id(),
        crate::codegen_support::compile_is_web_sapi(),
        &crate::codegen_support::ini_overrides(),
    );
    !config.enabled || config.validate_timestamps
}

/// Emits the routine a data file's record runs in place of its unit: a file holding the bytes it
/// was built from, or absent, runs the unit; a changed one (`elephc_datafile_changed`) is answered as an unknown path
/// is: by the include twin when a unit was compiled from its new bytes, else by the value read
/// again. What both refuse never answers the build's old value: `require` stops the program,
/// `include` warns, leaves a file it was the first to mark unmarked, and evaluates to `false`.
fn emit_data_revalidation(
    emitter: &mut Emitter,
    index: usize,
    (path, length): (&str, usize),
    (size, digest): (u64, &str),
    unit: &str,
    fatal: &[(String, usize); 2],
    twin: Option<&str>,
    cell: &str,
) -> String {
    let label = format!("__rt_data_include_{index}");
    let prefix = emitter.target.platform.local_label_prefix();
    let unchanged = format!("{prefix}compiled_include_unchanged_{index}");
    let refused = format!("{prefix}compiled_include_refused_{index}");
    let arch = emitter.target.arch;
    let args = match arch {
        Arch::AArch64 => ["x0", "x1", "x2", "x3", "x4"],
        Arch::X86_64 => ["rdi", "rsi", "rdx", "rcx", "r8"],
    };
    emitter.blank();
    if arch == Arch::AArch64 { emitter.raw(".align 2"); }
    emitter.label_global(&label);
    abi::emit_frame_prologue(emitter, FRAME);
    abi::store_at_offset(emitter, args[1], SITE_FLAGS);                         // the include's flags
    abi::emit_symbol_address(emitter, args[0], path);
    abi::store_at_offset(emitter, args[0], PATH);
    abi::emit_load_int_immediate(emitter, args[1], length as i64);
    abi::store_at_offset(emitter, args[1], LEN);
    abi::emit_load_int_immediate(emitter, args[2], size as i64);
    abi::emit_symbol_address(emitter, args[3], digest);
    abi::emit_frame_slot_address(emitter, args[4], CANON_LEN);
    emitter.bl_c("elephc_datafile_changed");                                    // null: the build's value stands
    let new_length = match arch {
        Arch::AArch64 => {
            emitter.instruction(&format!("cbz x0, {unchanged}"));               // unchanged or absent file
            "x9"
        }
        Arch::X86_64 => {
            emitter.instruction("test rax, rax");                               // unchanged or absent file
            emitter.instruction(&format!("jz {unchanged}"));
            "r9"
        }
    };
    abi::store_at_offset(emitter, abi::int_result_reg(emitter), CANON);
    if let Some(twin) = twin {
        let not_mine = format!("{prefix}compiled_include_changed_{index}");
        abi::emit_load_int_immediate(emitter, abi::int_result_reg(emitter), 0);
        abi::store_at_offset(emitter, abi::int_result_reg(emitter), FLAGS); // the routine already resolved `_once`
        emit_twin_dispatch(emitter, twin, &not_mine);
    }
    abi::load_at_offset(emitter, new_length, CANON_LEN);
    match arch {
        Arch::AArch64 => emitter.instruction(&format!("cbz x9, {refused}")),    // no literal any more
        Arch::X86_64 => {
            emitter.instruction("test r9, r9");                                 // no literal any more
            emitter.instruction(&format!("jz {refused}"));
        }
    }
    emit_unserialize_value(emitter);
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
    emitter.label(&refused);
    // `require` stops the program. `include` warns and answers false, and a file this include
    // was the first to mark is not included.
    let required = format!("{prefix}compiled_include_required_{index}");
    let unmarked = format!("{prefix}compiled_include_unmarked_{index}");
    abi::load_at_offset(emitter, abi::int_result_reg(emitter), SITE_FLAGS);
    match arch {
        Arch::AArch64 => {
            emitter.instruction(&format!("tbnz x0, #1, {required}"));           // require?
            emitter.instruction(&format!("tbz x0, #8, {unmarked}"));            // included before this include
            abi::emit_store_zero_to_symbol(emitter, cell, 0);
        }
        Arch::X86_64 => {
            emitter.instruction("test rax, 2");                                 // require?
            emitter.instruction(&format!("jnz {required}"));
            emitter.instruction(&format!("test rax, {NEWLY_MARKED}"));          // included before this include?
            emitter.instruction(&format!("jz {unmarked}"));
            abi::emit_store_zero_to_symbol(emitter, cell, 0);
        }
    }
    emitter.label(&unmarked);
    emit_refused_call(emitter, PATH, LEN, SITE_FLAGS);
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
    emitter.label(&required);
    write_fatal(emitter, &fatal[0].0, fatal[0].1, abi::FatalPiece::Head);
    write_fatal_path(emitter);
    write_fatal(emitter, &fatal[1].0, fatal[1].1, abi::FatalPiece::Tail);
    abi::emit_exit(emitter, 255);
    emitter.label(&unchanged);
    abi::emit_frame_restore(emitter, FRAME);
    match arch {
        Arch::AArch64 => {
            emitter.instruction("mov x0, #0");                                  // null func_get_args collector
            emitter.instruction(&format!("b {unit}"));                          // run the compiled unit
        }
        Arch::X86_64 => {
            emitter.instruction("xor edi, edi");                                // null func_get_args collector
            emitter.instruction(&format!("jmp {unit}"));                        // run the compiled unit
        }
    }
    label
}

/// Unserializes the reader's answer saved at `CANON`/`CANON_LEN` into the result register.
fn emit_unserialize_value(emitter: &mut Emitter) {
    abi::emit_call_label(emitter, "__rt_unserialize_begin");
    abi::emit_call_label(emitter, "__rt_unserialize_inherit_policy");
    let (text, text_len) = abi::string_result_regs(emitter);
    abi::load_at_offset(emitter, text, CANON);
    abi::load_at_offset(emitter, text_len, CANON_LEN);
    abi::emit_call_label(emitter, "__rt_unserialize_mixed");                    // an owned boxed value
    abi::emit_call_label(emitter, "__rt_unserialize_end");
}

/// Emits the include table, its lookup, `__rt_compiled_include` and `__rt_include_failed`.
pub(super) fn emit_compiled_include(module: &Module, emitter: &mut Emitter, data: &mut DataSection) {
    let Some(includes) = module.compiled_includes.as_ref() else { return };
    let activations = declaration_activation_cells(module);
    let initializers = file_scope_initializers(module);
    let revalidate = revalidates_data_files();
    let twin = module
        .functions
        .iter()
        .any(|function| function.name == crate::include_twins::INCLUDE_TWIN_FUNCTION)
        .then(|| crate::names::function_symbol(crate::include_twins::INCLUDE_TWIN_FUNCTION));
    let changed = [
        data.add_string(b"\nFatal error: Uncaught Error: Cannot include '"),
        data.add_string(
            b"': it changed since the build and no longer only returns a literal; rebuild the program\n",
        ),
    ];
    let mut words = Vec::new();
    let mut keys = Vec::new();
    let aliases = spelled_aliases(&program_literals(module), includes);
    for (include, spelling) in includes
        .iter()
        .map(|include| (include, None))
        .chain(aliases.iter().map(|(index, spelling)| (&includes[*index], Some(spelling))))
    {
        let key = match spelling {
            Some(spelling) => spelling.as_bytes().to_vec(),
            None => include.canonical_path.as_os_str().as_encoded_bytes().to_vec(),
        };
        let (path, length) = data.add_string(&key);
        keys.push(key);
        let cell = data.add_comm(include_guard_symbol(&include.canonical_path), 8);
        let info = match &include.kind {
            CompiledIncludeKind::Declarations => {
                let cells = activations.get(&include.canonical_path);
                let initializer = initializers.get(&include.canonical_path);
                if cells.is_none() && initializer.is_none() {
                    DataWord::U64(0)
                } else {
                    DataWord::Symbol(emit_declaration_activation(
                        emitter,
                        data,
                        keys.len(),
                        cells.map_or(&[], Vec::as_slice),
                        initializer.map(String::as_str),
                    ))
                }
            }
            CompiledIncludeKind::NotCompiled => DataWord::U64(1),
            CompiledIncludeKind::Unit(function) => {
                let unit = crate::names::function_symbol(function);
                match include.data_stamp.filter(|_| revalidate) {
                    Some((size, digest)) => {
                        let (digest, _) = data.add_string(&digest);
                        DataWord::Symbol(emit_data_revalidation(
                            emitter, keys.len(), (path.as_str(), length), (size, &digest), &unit, &changed,
                            twin.as_deref(), &cell,
                        ))
                    }
                    None => DataWord::Symbol(unit),
                }
            }
        };
        words.extend([
            DataWord::Symbol(path),
            DataWord::U64(length as u64),
            DataWord::Symbol(cell),
            info,
        ]);
    }
    debug_assert_eq!(words.len(), (includes.len() + aliases.len()) * RECORD / 8);
    let table = data.add_words(words);
    emit_lookup(emitter, data, LOOKUP, "compiled_include_lookup", &table, &keys, OnMatch::Record);
    let words_for = |data: &mut DataSection, texts: [&str; 4]| {
        let mut words = Vec::new();
        for text in texts {
            let (label, length) = data.add_string(text.as_bytes());
            words.extend([DataWord::Symbol(label), DataWord::U64(length as u64)]);
        }
        data.add_words(words)
    };
    let first = words_for(
        data,
        ["Warning: include(", "Warning: include_once(", "Warning: require(", "Warning: require_once("],
    );
    let second = words_for(
        data,
        [
            "Warning: include(): Failed opening '",
            "Warning: include_once(): Failed opening '",
            "Warning: require(): Failed opening '",
            "Warning: require_once(): Failed opening '",
        ],
    );
    let middle = data.add_string(b"): Failed to open stream: No such file or directory\n");
    let tail = data.add_string(b"' for inclusion\n");
    let not_compiled_head = data.add_string(b"\nFatal error: Uncaught Error: Cannot include '");
    let not_compiled_tail = data.add_string(
        b"': it is part of this build without the interpreter but its top level cannot be run from an include\n",
    );
    let template = module
        .functions
        .iter()
        .any(|function| function.name == crate::include_templates::INCLUDE_TEMPLATE_FUNCTION)
        .then(|| TemplateGlue {
            function: crate::names::function_symbol(crate::include_templates::INCLUDE_TEMPLATE_FUNCTION),
            table: data.add_string(&module.include_templates),
        });
    let twin = twin.map(|function| TwinGlue { function, template });
    let root = crate::resolver::confinement::root_bytes();
    let root = data.add_string(&root);
    emit_runtime_include(emitter, &root, &not_compiled_head, &not_compiled_tail, twin.as_ref());
    emit_include_failed(emitter, &first, &second, &middle, &tail);
    let uncompiled = data.add_string(
        b"): the file's content was not compiled into this program, rebuild it\n",
    );
    emit_include_refused(emitter, &first, &uncompiled);
}

/// The program's literal spellings of compiled files that are not their canonical path, each with
/// the index of the include it names: Composer's `autoload_static.php` lists its eager files as
/// `__DIR__ . '/..' . '/symfony/.../bootstrap.php'`, which folds to a `/composer/../` literal, and
/// every request of a compiled `--web` worker requires them again. Keyed under that spelling too,
/// the runtime lookup answers them without `realpath()`.
///
/// A literal joins only when the build's own `realpath()` maps it to that very file, which is the
/// same filesystem assumption the canonical table makes; the lexical normalization is just the
/// cheap filter that avoids a filesystem call per literal.
fn spelled_aliases(literals: &[String], includes: &[crate::ir::CompiledInclude]) -> Vec<(usize, String)> {
    let by_path: crate::fast_hash::FastMap<&std::path::Path, usize> = includes
        .iter()
        .enumerate()
        .map(|(index, include)| (include.canonical_path.as_path(), index))
        .collect();
    let mut seen = crate::fast_hash::FastSet::default();
    let mut aliases = Vec::new();
    for literal in literals {
        if !literal.starts_with('/') || !(literal.contains("/../") || literal.contains("/./") || literal.contains("//")) {
            continue;
        }
        let Some(normalized) = lexically_normalized(literal) else { continue };
        let Some(&index) = by_path.get(std::path::Path::new(&normalized)) else { continue };
        let resolves_there = std::fs::canonicalize(literal)
            .is_ok_and(|resolved| resolved == includes[index].canonical_path);
        if resolves_there && seen.insert(literal.as_str()) {
            aliases.push((index, literal.clone()));
        }
    }
    aliases
}

/// Every string literal the program can hand an include: the module's interned strings plus the
/// literals inside class static defaults, which are emitted on their own (Composer's eager-file
/// list is `ComposerStaticInit*::$files`, a static array default).
fn program_literals(module: &Module) -> Vec<String> {
    let mut literals = module.data.strings.clone();
    for info in module.class_infos.values() {
        for default in info.static_defaults.iter().flatten() {
            let probe = [crate::parser::ast::Stmt::new(
                crate::parser::ast::StmtKind::Echo(default.clone()),
                default.span,
            )];
            crate::parser::ast::visit::walk_nodes(&probe, &mut |node| {
                if let crate::parser::ast::visit::Node::Expr(expr) = node {
                    if let crate::parser::ast::ExprKind::StringLiteral(text) = &expr.kind {
                        literals.push(text.clone());
                    }
                }
            });
        }
    }
    literals
}

/// `path` with `.` and `name/..` segments and repeated separators folded away, or `None` when a
/// `..` would climb above the root.
fn lexically_normalized(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(format!("/{}", parts.join("/")))
}

/// The include twin's symbol, and the variants of the units when the program has any.
struct TwinGlue {
    function: String,
    template: Option<TemplateGlue>,
}

/// The dispatch function of the unit variants and the table a file is matched against.
struct TemplateGlue {
    function: String,
    table: (String, usize),
}

/// Displays one piece of the no-interpreter include fatal where `display_errors` says.
fn write_fatal(emitter: &mut Emitter, label: &str, length: usize, piece: abi::FatalPiece) {
    abi::emit_fatal_write_piece(emitter, label, length, piece);
}

/// Displays the path saved in the frame as the middle piece of the include fatal.
fn write_fatal_path(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => {
            abi::load_at_offset(emitter, "x0", PATH);
            abi::load_at_offset(emitter, "x1", LEN);
        }
        Arch::X86_64 => {
            abi::load_at_offset(emitter, "rdi", PATH);
            abi::load_at_offset(emitter, "rsi", LEN);
        }
    }
    abi::emit_fatal_write_call(emitter, abi::FatalPiece::Tail);
}

///
/// `twin` is the function answering an existing file the table does not know
/// (`crate::include_twins`); without it such a file fails to open like a missing one.
fn emit_runtime_include(
    emitter: &mut Emitter,
    root: &(String, usize),
    not_compiled_head: &(String, usize),
    not_compiled_tail: &(String, usize),
    twin: Option<&TwinGlue>,
) {
    let prefix = emitter.target.platform.local_label_prefix();
    let l = |name: &str| format!("{prefix}compiled_include_{name}");
    let (unknown, answer_true, dispatch, not_once, decl_done, not_decl, run, not_compiled) = (
        l("unknown"), l("true"), l("dispatch"), l("not_once"), l("decl_done"), l("not_decl"),
        l("run"), l("not_compiled"),
    );
    // The table holds the canonical paths the compiler resolved, so a path spelled exactly as one
    // of them names that file: it is answered without `realpath()`, whose filesystem walk was a
    // twentieth of a compiled Symfony request (php's realpath cache saves it the same walk). Only a
    // path the table does not spell (`..`, relative, a symlink) is canonicalized first.
    let record = l("record");
    let foreign = l("foreign");
    emitter.blank();
    emitter.comment("--- runtime: no-interpreter include ---");
    if emitter.target.arch == Arch::AArch64 { emitter.raw(".align 2"); }
    emitter.label_global(COMPILED_INCLUDE);
    abi::emit_frame_prologue(emitter, FRAME);
    match emitter.target.arch {
        Arch::AArch64 => {
            abi::store_at_offset(emitter, "x1", PATH);
            abi::store_at_offset(emitter, "x2", LEN);
            abi::store_at_offset(emitter, "x3", FLAGS);
            emitter.instruction(&format!("cbz x2, {unknown}"));                 // an empty path names no file
            emitter.instruction("mov x0, x1");                                  // lookup(path as spelled, length)
            emitter.instruction("mov x1, x2");
            abi::emit_call_label(emitter, LOOKUP);                              // x0 = table record, or 0
            abi::store_at_offset(emitter, "x0", RECORD_SLOT);
            emitter.instruction(&format!("cbnz x0, {record}"));                 // a canonical spelling needs no filesystem walk
            abi::load_at_offset(emitter, "x1", PATH);
            abi::load_at_offset(emitter, "x2", LEN);
            abi::emit_call_label(emitter, "__rt_realpath");                     // x1/x2 = owned canonical path, or 0/0
            emitter.instruction(&format!("cbz x1, {unknown}"));                 // an unresolvable path names no compiled file
            abi::store_at_offset(emitter, "x1", CANON);
            abi::store_at_offset(emitter, "x2", CANON_LEN);
            emitter.instruction("mov x0, x1");                                  // lookup(path, length)
            emitter.instruction("mov x1, x2");
            abi::emit_call_label(emitter, LOOKUP);                              // x0 = table record, or 0
            abi::store_at_offset(emitter, "x0", RECORD_SLOT);
            abi::load_at_offset(emitter, "x0", CANON);
            abi::emit_call_label(emitter, "__rt_heap_free");                    // the canonical path was only needed for the lookup
            emitter.label(&record);
            abi::load_at_offset(emitter, "x9", RECORD_SLOT);
            emitter.instruction(&format!("cbz x9, {foreign}"));                 // an existing file the build did not see
            abi::load_at_offset(emitter, "x3", FLAGS);
            emitter.instruction("ldr x10, [x9, #16]");                          // the file's guard cell
            emitter.instruction("ldr x11, [x10]");                              // 0 until something includes the file
            emitter.instruction("ldr x12, [x9, #24]");                          // what a record's include does
            emitter.instruction(&format!("tbz x3, #0, {not_once}"));            // plain include?
            emitter.instruction(&format!("cbnz x11, {answer_true}"));           // `_once` of an included file: true
            emitter.instruction(&format!("b {dispatch}"));
            emitter.label(&not_once);
            emitter.instruction(&format!("tbz x3, #2, {dispatch}"));            // a value-using plain include always runs
            emitter.instruction("cmp x11, #2");                                 // 2 = the compiler already ran it
            emitter.instruction(&format!("b.eq {answer_true}"));                // a discarded include of that: nothing left to do
            emitter.label(&dispatch);
            emitter.instruction(&format!("cbnz x12, {not_decl}"));
            emitter.instruction(&format!("cbnz x11, {decl_done}"));
            emitter.instruction("mov x11, #1");                                 // included by this request
            emitter.instruction("str x11, [x10]");
            emitter.label(&decl_done);
            emitter.instruction("mov x0, #1");                                  // a declaration file evaluates to int 1
            emit_box_current_value_as_mixed(emitter, &PhpType::Int);
            abi::emit_frame_restore(emitter, FRAME);
            abi::emit_return(emitter);
            emitter.label(&not_decl);
            emitter.instruction("cmp x12, #1");
            emitter.instruction(&format!("b.eq {not_compiled}"));
            emitter.instruction(&format!("cbnz x11, {run}"));                   // keep a compiler mark as it is
            emitter.instruction("mov x11, #1");                                 // included by this request
            emitter.instruction("str x11, [x10]");
            emitter.instruction("orr x3, x3, #256");                            // NEWLY_MARKED: this include marked it
            abi::store_at_offset(emitter, "x3", FLAGS);
            emitter.label(&run);
            abi::load_at_offset(emitter, "x1", FLAGS);                          // a data file's routine reads them
            emitter.instruction("mov x0, #0");                                  // null func_get_args collector
            emitter.instruction("blr x12");                                     // x0 = the include's value
            abi::emit_frame_restore(emitter, FRAME);
            abi::emit_return(emitter);
            emitter.label(&answer_true);
            emitter.instruction("mov x0, #1");
            emit_box_current_value_as_mixed(emitter, &PhpType::Bool);
            abi::emit_frame_restore(emitter, FRAME);
            abi::emit_return(emitter);
            emitter.label(&foreign);
            emit_foreign_include(emitter, root, &unknown, twin);
            emitter.label(&unknown);
            abi::load_at_offset(emitter, "x1", PATH);
            abi::load_at_offset(emitter, "x2", LEN);
            abi::load_at_offset(emitter, "x3", FLAGS);
            abi::emit_call_label(emitter, FAILED);                              // warnings, then false (null for a failed require)
            abi::emit_frame_restore(emitter, FRAME);
            abi::emit_return(emitter);
        }
        Arch::X86_64 => {
            abi::store_at_offset(emitter, "rax", PATH);
            abi::store_at_offset(emitter, "rdx", LEN);
            abi::store_at_offset(emitter, "rcx", FLAGS);
            emitter.instruction("test rdx, rdx");                               // an empty path names no file
            emitter.instruction(&format!("jz {unknown}"));
            emitter.instruction("mov rdi, rax");                                // lookup(path as spelled, length)
            emitter.instruction("mov rsi, rdx");
            abi::emit_call_label(emitter, LOOKUP);                              // rax = table record, or 0
            abi::store_at_offset(emitter, "rax", RECORD_SLOT);
            emitter.instruction("test rax, rax");                               // a canonical spelling needs no filesystem walk
            emitter.instruction(&format!("jnz {record}"));
            abi::load_at_offset(emitter, "rax", PATH);
            abi::load_at_offset(emitter, "rdx", LEN);
            abi::emit_call_label(emitter, "__rt_realpath");                     // rax/rdx = owned canonical path, or 0/0
            emitter.instruction("test rax, rax");                               // an unresolvable path names no compiled file
            emitter.instruction(&format!("jz {unknown}"));
            abi::store_at_offset(emitter, "rax", CANON);
            abi::store_at_offset(emitter, "rdx", CANON_LEN);
            emitter.instruction("mov rdi, rax");                                // lookup(path, length)
            emitter.instruction("mov rsi, rdx");
            abi::emit_call_label(emitter, LOOKUP);                              // rax = table record, or 0
            abi::store_at_offset(emitter, "rax", RECORD_SLOT);
            abi::load_at_offset(emitter, "rax", CANON);
            abi::emit_call_label(emitter, "__rt_heap_free");                    // the canonical path was only needed for the lookup
            emitter.label(&record);
            abi::load_at_offset(emitter, "r9", RECORD_SLOT);
            emitter.instruction("test r9, r9");                                 // not part of the build without the interpreter?
            emitter.instruction(&format!("jz {foreign}"));                      // an existing file the build did not see
            abi::load_at_offset(emitter, "rcx", FLAGS);
            emitter.instruction("mov r10, QWORD PTR [r9 + 16]");                // the file's guard cell
            emitter.instruction("mov r11, QWORD PTR [r10]");                    // 0 until something includes the file
            emitter.instruction("mov r8, QWORD PTR [r9 + 24]");                 // what a record's include does
            emitter.instruction("test rcx, 1");                                 // `_once`?
            emitter.instruction(&format!("jz {not_once}"));
            emitter.instruction("test r11, r11");
            emitter.instruction(&format!("jnz {answer_true}"));                 // `_once` of an included file: true
            emitter.instruction(&format!("jmp {dispatch}"));
            emitter.label(&not_once);
            emitter.instruction("test rcx, 4");                                 // statement include (value discarded)?
            emitter.instruction(&format!("jz {dispatch}"));                     // a value-using plain include always runs
            emitter.instruction("cmp r11, 2");                                  // 2 = the compiler already ran it
            emitter.instruction(&format!("je {answer_true}"));
            emitter.label(&dispatch);
            emitter.instruction("test r8, r8");
            emitter.instruction(&format!("jnz {not_decl}"));
            emitter.instruction("test r11, r11");
            emitter.instruction(&format!("jnz {decl_done}"));
            emitter.instruction("mov QWORD PTR [r10], 1");                      // included by this request
            emitter.label(&decl_done);
            emitter.instruction("mov eax, 1");                                  // a declaration file evaluates to int 1
            emit_box_current_value_as_mixed(emitter, &PhpType::Int);
            abi::emit_frame_restore(emitter, FRAME);
            abi::emit_return(emitter);
            emitter.label(&not_decl);
            emitter.instruction("cmp r8, 1");
            emitter.instruction(&format!("je {not_compiled}"));
            emitter.instruction("test r11, r11");
            emitter.instruction(&format!("jnz {run}"));                         // keep a compiler mark as it is
            emitter.instruction("mov QWORD PTR [r10], 1");                      // included by this request
            emitter.instruction("or rcx, 256");                                 // NEWLY_MARKED: this include marked it
            abi::store_at_offset(emitter, "rcx", FLAGS);
            emitter.label(&run);
            abi::load_at_offset(emitter, "rsi", FLAGS);                         // a data file's routine reads them
            emitter.instruction("xor edi, edi");                                // null func_get_args collector
            emitter.instruction("call r8");                                     // rax = the include's value
            abi::emit_frame_restore(emitter, FRAME);
            abi::emit_return(emitter);
            emitter.label(&answer_true);
            emitter.instruction("mov eax, 1");
            emit_box_current_value_as_mixed(emitter, &PhpType::Bool);
            abi::emit_frame_restore(emitter, FRAME);
            abi::emit_return(emitter);
            emitter.label(&foreign);
            emit_foreign_include(emitter, root, &unknown, twin);
            emitter.label(&unknown);
            abi::load_at_offset(emitter, "rax", PATH);
            abi::load_at_offset(emitter, "rdx", LEN);
            abi::load_at_offset(emitter, "rcx", FLAGS);
            abi::emit_call_label(emitter, FAILED);                              // warnings, then false (null for a failed require)
            abi::emit_frame_restore(emitter, FRAME);
            abi::emit_return(emitter);
        }
    }
    // Known to the build without the interpreter but not replayable: name the file and stop.
    emitter.label(&not_compiled);
    write_fatal(emitter, &not_compiled_head.0, not_compiled_head.1, abi::FatalPiece::Head);
    write_fatal_path(emitter);
    write_fatal(emitter, &not_compiled_tail.0, not_compiled_tail.1, abi::FatalPiece::Tail);
    abi::emit_exit(emitter, 255);
}

/// A path the table does not know, in the order it is answered: the include twin, when the
/// program has one, runs the unit compiled from the same bytes; else `elephc_datafile_read`
/// reads a file that only returns a literal; what both refuse fails in the twin (a rebuild is
/// needed) or, without a twin, at `failed`.
///
/// With a twin the data reader also answers `_once` forms, because the twin keeps the record of
/// what was included; without one nothing is kept and `_once` goes to `failed`.
fn emit_foreign_include(emitter: &mut Emitter, root: &(String, usize), failed: &str, twin: Option<&TwinGlue>) {
    let prefix = emitter.target.platform.local_label_prefix();
    let data = format!("{prefix}compiled_include_data");
    let refused = format!("{prefix}compiled_include_refused");
    let arch = emitter.target.arch;
    let result = abi::int_result_reg(emitter);
    match twin {
        Some(twin) => {
            let name = twin.function.as_str();
            emit_twin_dispatch(emitter, name, &data);
            if let Some(template) = &twin.template {
                emit_template_include(emitter, root, name, template);
            }
        }
        None => {
            abi::load_at_offset(emitter, result, FLAGS);
            match arch {
                Arch::AArch64 => emitter.instruction(&format!("tbnz x0, #0, {failed}")), // no `_once` record to keep
                Arch::X86_64 => {
                    emitter.instruction("test rax, 1");                         // no `_once` record to keep
                    emitter.instruction(&format!("jnz {failed}"));
                }
            }
        }
    }
    emit_data_file_read(emitter, root, if twin.is_some() { &refused } else { failed });
    if let Some(twin) = twin {
        abi::store_at_offset(emitter, result, RECORD_SLOT);
        emit_twin_call(emitter, &twin.function, crate::include_twins::TWIN_RECORD);
        abi::emit_call_label(emitter, "__rt_decref_mixed");                     // release its boxed true
        abi::load_at_offset(emitter, result, RECORD_SLOT);
    }
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
    if let Some(twin) = twin {
        emitter.label(&refused);
        let required = format!("{prefix}compiled_include_refused_required");
        abi::load_at_offset(emitter, result, FLAGS);
        match arch {
            Arch::AArch64 => emitter.instruction(&format!("tbnz x0, #1, {required}")), // require?
            Arch::X86_64 => {
                emitter.instruction("test rax, 2");                             // require?
                emitter.instruction(&format!("jnz {required}"));
            }
        }
        emit_refused_call(emitter, PATH, LEN, FLAGS);                           // include: warning, then false
        abi::emit_frame_restore(emitter, FRAME);
        abi::emit_return(emitter);
        emitter.label(&required);
        emit_twin_call(emitter, &twin.function, 0);                             // throws: no unit has these bytes
        abi::emit_frame_restore(emitter, FRAME);
        abi::emit_return(emitter);
    }
}

/// Answers a file that matches a unit variant: the reader matches the bytes and takes the hole
/// values from the one buffer it read, the twin records the path, and the dispatch function runs
/// the variant with them. A file matching none falls through.
fn emit_template_include(emitter: &mut Emitter, root: &(String, usize), twin: &str, template: &TemplateGlue) {
    let prefix = emitter.target.platform.local_label_prefix();
    let unmatched = format!("{prefix}compiled_include_unmatched");
    let arch = emitter.target.arch;
    let result = abi::int_result_reg(emitter);
    let args = match arch {
        Arch::AArch64 => ["x0", "x1", "x2", "x3", "x4", "x5", "x6"],
        Arch::X86_64 => ["rdi", "rsi", "rdx", "rcx", "r8", "r9", ""],
    };
    if arch == Arch::X86_64 {
        // The seventh argument travels on the stack, which stays 16-byte aligned.
        abi::emit_frame_slot_address(emitter, "rax", CANON_LEN);
        emitter.instruction("sub rsp, 8");                                      // keep the call aligned
        emitter.instruction("push rax");                                        // seventh argument: out length
    }
    abi::load_at_offset(emitter, args[0], PATH);
    abi::load_at_offset(emitter, args[1], LEN);
    abi::emit_symbol_address(emitter, args[2], &root.0);
    abi::emit_load_int_immediate(emitter, args[3], root.1 as i64);
    abi::emit_symbol_address(emitter, args[4], &template.table.0);
    abi::emit_load_int_immediate(emitter, args[5], template.table.1 as i64);
    if arch == Arch::AArch64 {
        abi::emit_frame_slot_address(emitter, args[6], CANON_LEN);
    }
    emitter.bl_c("elephc_datafile_match");                                      // serialized (id, values), or null
    if arch == Arch::X86_64 {
        emitter.instruction("add rsp, 16");                                     // drop the stacked argument
    }
    match arch {
        Arch::AArch64 => emitter.instruction(&format!("cbz x0, {unmatched}")),  // no variant has these bytes
        Arch::X86_64 => {
            emitter.instruction("test rax, rax");                               // no variant has these bytes
            emitter.instruction(&format!("jz {unmatched}"));
        }
    }
    abi::store_at_offset(emitter, result, CANON);
    emit_twin_call(emitter, twin, crate::include_twins::TWIN_RECORD);
    abi::emit_call_label(emitter, "__rt_decref_mixed");                         // release its boxed true
    // The match goes over as the reader's own text: the helper owns nothing a throw could strand.
    abi::load_at_offset(emitter, args[0], PATH);
    abi::load_at_offset(emitter, args[1], LEN);
    abi::load_at_offset(emitter, args[2], CANON);
    abi::load_at_offset(emitter, args[3], CANON_LEN);
    match arch {
        Arch::AArch64 => emitter.instruction("mov x4, #0"),                     // null func_get_args collector
        Arch::X86_64 => emitter.instruction("xor r8d, r8d"),                    // null func_get_args collector
    }
    abi::emit_call_label(emitter, &template.function);                          // the file's boxed value
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
    emitter.label(&unmatched);
}

/// Asks the twin whether a unit has the bytes of the file named in the frame: if so runs it and
/// returns its value from the routine; else continues at `not_mine`, which it places.
fn emit_twin_dispatch(emitter: &mut Emitter, twin: &str, not_mine: &str) {
    let arch = emitter.target.arch;
    let scratch = match arch {
        Arch::AArch64 => "x9",
        Arch::X86_64 => "r9",
    };
    emit_twin_call(emitter, twin, crate::include_twins::TWIN_PROBE);            // boxed bool: does a unit answer it?
    match arch {
        Arch::AArch64 => emitter.instruction("ldr x9, [x0, #8]"),               // the bool's payload
        Arch::X86_64 => emitter.instruction("mov r9, QWORD PTR [rax + 8]"),     // the bool's payload
    }
    abi::store_at_offset(emitter, scratch, RECORD_SLOT);
    abi::emit_call_label(emitter, "__rt_decref_mixed");                         // release the probe's box
    abi::load_at_offset(emitter, scratch, RECORD_SLOT);
    match arch {
        Arch::AArch64 => emitter.instruction(&format!("cbz x9, {not_mine}")),   // no unit has these bytes
        Arch::X86_64 => {
            emitter.instruction("test r9, r9");                                 // no unit has these bytes
            emitter.instruction(&format!("jz {not_mine}"));
        }
    }
    emit_twin_call(emitter, twin, 0);
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
    emitter.label(not_mine);
}

/// Calls `__rt_include_refused` with the path, length and flags saved at these frame slots.
fn emit_refused_call(emitter: &mut Emitter, path: usize, length: usize, flags: usize) {
    let regs = match emitter.target.arch {
        Arch::AArch64 => ["x1", "x2", "x3"],
        Arch::X86_64 => ["rax", "rdx", "rcx"],
    };
    for (reg, slot) in regs.into_iter().zip([path, length, flags]) {
        abi::load_at_offset(emitter, reg, slot);
    }
    abi::emit_call_label(emitter, REFUSED);                                     // the boxed false
}

/// `__rt_include_refused`: an `include` of a file that exists but whose content nothing compiled
/// answers. It warns through the program's error handler, honouring `@` and `error_reporting`,
/// and evaluates to `false`. A handler that throws leaves through here with nothing owned.
fn emit_include_refused(emitter: &mut Emitter, first: &str, tail: &(String, usize)) {
    emitter.blank();
    emitter.comment("--- runtime: include of content nothing compiled ---");
    if emitter.target.arch == Arch::AArch64 { emitter.raw(".align 2"); }
    emitter.label_global(REFUSED);
    abi::emit_frame_prologue(emitter, FRAME);
    let (path, length, flags, table, index, text, text_len) = match emitter.target.arch {
        Arch::AArch64 => ("x1", "x2", "x3", "x10", "x9", "x1", "x2"),
        Arch::X86_64 => ("rax", "rdx", "rcx", "r10", "rcx", "rdi", "rsi"),
    };
    abi::store_at_offset(emitter, path, PATH);
    abi::store_at_offset(emitter, length, LEN);
    abi::store_at_offset(emitter, flags, FLAGS);
    abi::emit_symbol_address(emitter, table, first);
    abi::load_at_offset(emitter, index, FLAGS);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("and x9, x9, #3");                              // construct = (required << 1) | once
            emitter.instruction("add x10, x10, x9, lsl #4");                    // 16 bytes per {pointer, length} entry
            emitter.instruction("ldr x1, [x10]");                               // "Warning: include(" and friends
            emitter.instruction("ldr x2, [x10, #8]");
        }
        Arch::X86_64 => {
            emitter.instruction("and rcx, 3");                                  // construct = (required << 1) | once
            emitter.instruction("shl rcx, 4");                                  // 16 bytes per {pointer, length} entry
            emitter.instruction("add r10, rcx");
            emitter.instruction("mov rdi, QWORD PTR [r10]");                    // "Warning: include(" and friends
            emitter.instruction("mov rsi, QWORD PTR [r10 + 8]");
        }
    }
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");
    abi::load_at_offset(emitter, text, PATH);
    abi::load_at_offset(emitter, text_len, LEN);
    abi::emit_call_label(emitter, "__rt_diag_warning_fragment");                // the path as written
    abi::emit_symbol_address(emitter, text, &tail.0);
    abi::emit_load_int_immediate(emitter, text_len, tail.1 as i64);
    abi::emit_call_label(emitter, "__rt_diag_warning");                         // complete the warning line
    abi::emit_load_int_immediate(emitter, abi::int_result_reg(emitter), 0);     // the include evaluates to false
    emit_box_current_value_as_mixed(emitter, &PhpType::Bool);
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
}

/// Calls the include twin with the path and flags saved in the frame, plus `extra` flag bits.
fn emit_twin_call(emitter: &mut Emitter, twin: &str, extra: i64) {
    let (path, length, flags) = match emitter.target.arch {
        Arch::AArch64 => ("x0", "x1", "x2"),
        Arch::X86_64 => ("rdi", "rsi", "rdx"),
    };
    abi::load_at_offset(emitter, path, PATH);
    abi::load_at_offset(emitter, length, LEN);
    abi::load_at_offset(emitter, flags, FLAGS);
    if extra != 0 {
        match emitter.target.arch {
            Arch::AArch64 => emitter.instruction(&format!("orr x2, x2, #{extra}")), // ask for another mode
            Arch::X86_64 => emitter.instruction(&format!("or rdx, {extra}")),   // ask for another mode
        }
    }
    match emitter.target.arch {
        Arch::AArch64 => emitter.instruction("mov x3, #0"),                     // null func_get_args collector, as for a unit
        Arch::X86_64 => emitter.instruction("xor ecx, ecx"),                    // null func_get_args collector, as for a unit
    }
    abi::emit_call_label(emitter, twin);                                        // the function's boxed answer
}

/// Reads a file that only returns a literal into the result register, or jumps to `refused`.
///
/// The reader answers `serialize()` text made of data tags only, so `unserialize` creates no
/// object and runs no code. Nothing is kept between two includes.
fn emit_data_file_read(emitter: &mut Emitter, root: &(String, usize), refused: &str) {
    let arch = emitter.target.arch;
    let (path, length, root_ptr, root_len, out) = match arch {
        Arch::AArch64 => ("x0", "x1", "x2", "x3", "x4"),
        Arch::X86_64 => ("rdi", "rsi", "rdx", "rcx", "r8"),
    };
    abi::load_at_offset(emitter, path, PATH);
    abi::load_at_offset(emitter, length, LEN);
    abi::emit_symbol_address(emitter, root_ptr, &root.0);
    abi::emit_load_int_immediate(emitter, root_len, root.1 as i64);
    abi::emit_frame_slot_address(emitter, out, CANON_LEN);
    emitter.bl_c("elephc_datafile_read");                                       // the serialized value, or null
    match arch {
        Arch::AArch64 => emitter.instruction(&format!("cbz x0, {refused}")),    // not a readable literal file
        Arch::X86_64 => {
            emitter.instruction("test rax, rax");                               // not a readable literal file
            emitter.instruction(&format!("jz {refused}"));
        }
    }
    abi::store_at_offset(emitter, abi::int_result_reg(emitter), CANON);
    emit_unserialize_value(emitter);
}

/// `__rt_include_failed`: php's failed-open for a path nothing compiled answers.
///
/// Two warnings (`include(PATH): Failed to open stream: ...`, then `include(): Failed opening
/// 'PATH' for inclusion`), then `false`; a `require` stops after the first warning and answers
/// a null result, for which the include site throws php's `Error`.
fn emit_include_failed(
    emitter: &mut Emitter,
    first: &str,
    second: &str,
    middle: &(String, usize),
    tail: &(String, usize),
) {
    let prefix = emitter.target.platform.local_label_prefix();
    let returns_false = format!("{prefix}include_failed_false");
    let required = format!("{prefix}include_failed_required");
    emitter.blank();
    emitter.comment("--- runtime: include failed to open ---");
    if emitter.target.arch == Arch::AArch64 { emitter.raw(".align 2"); }
    emitter.label_global(FAILED);
    abi::emit_frame_prologue(emitter, FRAME);
    match emitter.target.arch {
        Arch::AArch64 => {
            abi::store_at_offset(emitter, "x1", PATH);
            abi::store_at_offset(emitter, "x2", LEN);
            abi::store_at_offset(emitter, "x3", FLAGS);
            emitter.instruction("and x9, x3, #3");                              // construct = (required << 1) | once
            emitter.instruction("lsl x9, x9, #4");                              // 16 bytes per {pointer, length} entry
            abi::store_at_offset(emitter, "x9", CANON);
            for table in [first, second] {
                abi::emit_symbol_address(emitter, "x10", table);
                abi::load_at_offset(emitter, "x9", CANON);
                emitter.instruction("add x10, x10, x9");
                emitter.instruction("ldr x1, [x10]");                           // "Warning: include(" and friends
                emitter.instruction("ldr x2, [x10, #8]");
                abi::emit_call_label(emitter, "__rt_diag_warning_fragment");
                abi::load_at_offset(emitter, "x1", PATH);
                abi::load_at_offset(emitter, "x2", LEN);
                abi::emit_call_label(emitter, "__rt_diag_warning_fragment");    // the path as written
                let (label, length) = if table == first { middle } else { tail };
                abi::emit_symbol_address(emitter, "x1", label);
                emitter.instruction(&format!("mov x2, #{length}"));
                abi::emit_call_label(emitter, "__rt_diag_warning");             // complete the warning line
                if table == first {
                    // php reports a failed `require` as the Error alone after the stream warning.
                    abi::load_at_offset(emitter, "x3", FLAGS);
                    emitter.instruction(&format!("tbnz x3, #1, {required}"));
                }
            }
            emitter.instruction(&format!("b {returns_false}"));                 // include: false
        }
        Arch::X86_64 => {
            abi::store_at_offset(emitter, "rax", PATH);
            abi::store_at_offset(emitter, "rdx", LEN);
            abi::store_at_offset(emitter, "rcx", FLAGS);
            emitter.instruction("and rcx, 3");                                  // construct = (required << 1) | once
            emitter.instruction("shl rcx, 4");                                  // 16 bytes per {pointer, length} entry
            abi::store_at_offset(emitter, "rcx", CANON);
            for table in [first, second] {
                abi::emit_symbol_address(emitter, "r10", table);
                abi::load_at_offset(emitter, "rcx", CANON);
                emitter.instruction("add r10, rcx");
                emitter.instruction("mov rdi, QWORD PTR [r10]");                // "Warning: include(" and friends
                emitter.instruction("mov rsi, QWORD PTR [r10 + 8]");
                abi::emit_call_label(emitter, "__rt_diag_warning_fragment");
                abi::load_at_offset(emitter, "rdi", PATH);
                abi::load_at_offset(emitter, "rsi", LEN);
                abi::emit_call_label(emitter, "__rt_diag_warning_fragment");    // the path as written
                let (label, length) = if table == first { middle } else { tail };
                abi::emit_symbol_address(emitter, "rdi", label);
                emitter.instruction(&format!("mov esi, {length}"));
                abi::emit_call_label(emitter, "__rt_diag_warning");             // complete the warning line
                if table == first {
                    // php reports a failed `require` as the Error alone after the stream warning.
                    abi::load_at_offset(emitter, "rcx", FLAGS);
                    emitter.instruction("test rcx, 2");                         // require?
                    emitter.instruction(&format!("jnz {required}"));
                }
            }
            emitter.instruction(&format!("jmp {returns_false}"));               // include: false
        }
    }
    // A failed `require` answers no value (a null result): the include site throws php's
    // catchable `Error` naming the path, so `catch`, `finally` and the uncaught report all apply.
    emitter.label(&required);
    abi::emit_load_int_immediate(emitter, abi::int_result_reg(emitter), 0);
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
    emitter.label(&returns_false);
    match emitter.target.arch {
        Arch::AArch64 => emitter.instruction("mov x0, #0"),                     // the include evaluates to false
        Arch::X86_64 => emitter.instruction("xor eax, eax"),
    }
    emit_box_current_value_as_mixed(emitter, &PhpType::Bool);
    abi::emit_frame_restore(emitter, FRAME);
    abi::emit_return(emitter);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::platform::Target;

    /// A literal that reaches a compiled file through `..` (Composer's eager-file list) is keyed
    /// under its spelling as well; one naming no compiled file, or climbing above the root, is not.
    #[test]
    fn composer_style_spellings_become_lookup_aliases() {
        let dir = std::env::temp_dir().join(format!("elephc-include-alias-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("vendor/composer")).unwrap();
        std::fs::create_dir_all(dir.join("vendor/poly")).unwrap();
        std::fs::write(dir.join("vendor/poly/bootstrap.php"), "<?php\n").unwrap();
        let canonical = std::fs::canonicalize(dir.join("vendor/poly/bootstrap.php")).unwrap();
        let root = canonical.parent().unwrap().parent().unwrap().display().to_string();
        let includes = vec![crate::ir::CompiledInclude {
            data_stamp: None,
            canonical_path: canonical.clone(),
            kind: CompiledIncludeKind::Declarations,
        }];
        let spelled = format!("{root}/composer/../poly/bootstrap.php");
        let literals = vec![
            spelled.clone(),
            format!("{root}/composer/../poly/missing.php"),
            canonical.display().to_string(),
            "/../../etc".to_string(),
        ];
        assert_eq!(spelled_aliases(&literals, &includes), vec![(0, spelled)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A runtime include first looks its path up as spelled and only canonicalizes on a miss:
    /// calling `realpath()` first made every compiled include of a Symfony request walk the
    /// filesystem.
    #[test]
    fn compiled_include_tries_the_spelled_path_before_realpath() {
        for name in ["macos-aarch64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            emit_runtime_include(&mut emitter, &("_r".to_string(), 0), &("_h".to_string(), 1), &("_t".to_string(), 1), None);
            let assembly = emitter.output();
            let lookup = assembly.find(LOOKUP).unwrap_or_else(|| panic!("{name}: lookup call"));
            let realpath = assembly.find("__rt_realpath").unwrap_or_else(|| panic!("{name}: realpath call"));
            assert!(lookup < realpath, "{name}: the spelled path is looked up before realpath()");
            assert_eq!(assembly.matches(LOOKUP).count(), 2, "{name}: one lookup as spelled, one canonical");
            let reader = assembly.find("elephc_datafile_read").unwrap_or_else(|| panic!("{name}: data reader"));
            let parsed = assembly.find("__rt_unserialize_mixed").unwrap_or_else(|| panic!("{name}: data value"));
            assert!(reader < parsed, "{name}: the file is read before its value is rebuilt");

            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            emit_runtime_include(&mut emitter, &("_r".to_string(), 0), &("_h".to_string(), 1), &("_t".to_string(), 1), Some(&TwinGlue { function: "_fn_twin".to_string(), template: None }));
            let assembly = emitter.output();
            let twin = assembly.find("_fn_twin").unwrap_or_else(|| panic!("{name}: an unknown existing file asks the twin"));
            let reader = assembly.find("elephc_datafile_read").unwrap_or_else(|| panic!("{name}: data reader"));
            assert!(twin < reader, "{name}: the reader only answers what no unit can run");
        }
    }

    /// A file the twin's bytes do not answer is matched against the unit variants before the data
    /// reader, and the variant runs with a cleared collector. On x86_64 the seventh argument is
    /// stacked with the stack kept 16-byte aligned.
    #[test]
    fn a_changed_file_is_matched_before_the_data_reader() {
        for (name, clear, call) in [
            ("macos-aarch64", "mov x4, #0", "bl _fn_template"),
            ("linux-aarch64", "mov x4, #0", "bl _fn_template"),
            ("linux-x86_64", "xor r8d, r8d", "call _fn_template"),
        ] {
            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            let glue = TwinGlue {
                function: "_fn_twin".to_string(),
                template: Some(TemplateGlue { function: "_fn_template".to_string(), table: ("_table".to_string(), 3) }),
            };
            emit_runtime_include(&mut emitter, &("_r".to_string(), 0), &("_h".to_string(), 1), &("_t".to_string(), 1), Some(&glue));
            let assembly = emitter.output();
            let matched = assembly.find("elephc_datafile_match").unwrap_or_else(|| panic!("{name}: matcher"));
            let reader = assembly.find("elephc_datafile_read").unwrap_or_else(|| panic!("{name}: data reader"));
            assert!(assembly.find("_fn_twin").unwrap() < matched && matched < reader, "{name}: order");
            let at = assembly.find(call).unwrap_or_else(|| panic!("{name}: variant call"));
            let cleared = assembly[..at].rfind(clear).unwrap_or_else(|| panic!("{name}: collector cleared"));
            assert!(assembly[cleared..at].lines().count() <= 2, "{name}: cleared right before the call");
            if name == "linux-x86_64" {
                let call_at = assembly[..reader].rfind("elephc_datafile_match").unwrap();
                let before = &assembly[..call_at];
                assert!(before.rfind("sub rsp, 8").is_some_and(|at| before[at..].contains("push rax")), "{name}: stacked argument");
                assert!(assembly[call_at..].contains("add rsp, 16"), "{name}: stack restored");
            }
        }
    }

    /// A program that records frame arguments gives every function a hidden collector parameter,
    /// the twin included: the routine passes it null, as it does to a unit. Left unset, a throw in
    /// the twin walked whatever the register held and ran off memory.
    #[test]
    fn the_twin_is_called_with_a_null_argument_collector() {
        for (name, clear, call) in [
            ("macos-aarch64", "mov x3, #0", "bl _fn_twin"),
            ("linux-aarch64", "mov x3, #0", "bl _fn_twin"),
            ("linux-x86_64", "xor ecx, ecx", "call _fn_twin"),
        ] {
            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            emit_runtime_include(&mut emitter, &("_r".to_string(), 0), &("_h".to_string(), 1), &("_t".to_string(), 1), Some(&TwinGlue { function: "_fn_twin".to_string(), template: None }));
            let assembly = emitter.output();
            let calls = assembly.match_indices(call).map(|(at, _)| at).collect::<Vec<_>>();
            assert_eq!(calls.len(), 4, "{name}: probe, run, record and refusal");
            for at in calls {
                let cleared = assembly[..at].rfind(clear).unwrap_or_else(|| panic!("{name}: collector cleared"));
                assert!(assembly[cleared..at].lines().count() <= 2, "{name}: cleared right before the call");
            }
        }
    }

    /// A data file's record compares the file with the build's stamp before it runs the unit; a
    /// changed one asks the twin first and is read again only when no unit has its bytes.
    #[test]
    fn data_file_records_look_at_the_file_before_running_the_unit() {
        for name in ["macos-aarch64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            let fatal = [("_h".to_string(), 1), ("_t".to_string(), 1)];
            let stamp = (10, "_digest");
            emit_data_revalidation(&mut emitter, 7, ("_p", 2), stamp, "_fn_unit", &fatal, Some("_fn_twin"), "_cell");
            let assembly = emitter.output();
            let check = assembly.find("elephc_datafile_changed").unwrap_or_else(|| panic!("{name}: check"));
            let unit = assembly.rfind("_fn_unit").unwrap_or_else(|| panic!("{name}: unit"));
            assert!(check < unit, "{name}: the file is looked at before the unit runs");
            let twin = assembly.find("_fn_twin").unwrap_or_else(|| panic!("{name}: a changed file asks the twin"));
            let reread = assembly.find("__rt_unserialize_mixed").unwrap_or_else(|| panic!("{name}: reread"));
            assert!(twin < reread, "{name}: the reader only answers what no unit can run");
            let same = assembly.find("compiled_include_unchanged_7").unwrap_or_else(|| panic!("{name}: same"));
            assert!(same < twin, "{name}: unchanged bytes leave for the unit without asking the twin");
            assert!(assembly.contains("__rt_include_refused"), "{name}: a refused `include` warns");
        }
    }
}
