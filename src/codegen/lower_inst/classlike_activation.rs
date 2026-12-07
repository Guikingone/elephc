//! Purpose:
//! Lowers explicit compiled interface activation events into request-local cells.
//!
//! Called from:
//! - `crate::codegen::lower_inst::lower_instruction()` for `Op::ClassLikeActivate`.
//!
//! Key details:
//! - A second activation of the same interface is php's compile-time fatal
//!   `Cannot redeclare interface X (previously declared in F:L)`: it ends the program and no
//!   `catch` sees it, so it is not lowered as a throwable.

use super::*;

/// Marks a compiled interface as declared for this request, or stops the program with php's
/// redeclaration fatal when an earlier activation already declared it.
///
/// A source the autoload pass spliced in only raises the cell (see the body comment). The fatal
/// names the declaration's file and line, which is both the "previously declared" location and
/// the location of the failing declaration, as php reports it.
pub(super) fn lower_classlike_activate(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
) -> Result<()> {
    let Some(Immediate::ClassLikeActivation(activation)) = &inst.immediate else {
        return Err(CodegenIrError::invalid_module(
            "class_like_activate requires typed declaration identity",
        ));
    };
    let (source, kind, name) = (&activation.source, &activation.kind, &activation.name);
    let noun = match kind {
        crate::parser::ast::ClassLikeKind::Class => "class",
        crate::parser::ast::ClassLikeKind::Interface => "interface",
        crate::parser::ast::ClassLikeKind::Trait => "trait",
        crate::parser::ast::ClassLikeKind::Enum => "enum",
        crate::parser::ast::ClassLikeKind::Function => "function",
    };
    let name = ctx
        .module
        .data
        .strings
        .get(name.as_raw() as usize)
        .ok_or_else(|| CodegenIrError::missing_entry("data string", name.as_raw()))?;
    let cell = crate::names::classlike_activation_symbol(*kind, name);
    ctx.data.add_comm(cell.clone(), 8);
    // A declaration the compiler carries but nothing has included yet: the cell exists and stays
    // clear, and the include that reaches the file raises it (`closed_include`).
    if activation.starts_inactive {
        return Ok(());
    }
    let unit = ctx.module.source_catalog().and_then(|catalog| catalog.get(*source));
    // A source the autoload pass spliced in stands for the AUTOLOADER's inclusion, which php
    // performs at most once and only while the symbol is missing. When something dynamic asked
    // first, the interpreter already raised this cell as it skipped that include
    // (`__elephc_eval_source_activate`), so finding it raised here is that same single load.
    let autoloaded =
        unit.is_some_and(|unit| ctx.module.preincluded_sources.contains(&unit.canonical_path));
    if autoloaded {
        let value = abi::temp_int_reg(ctx.emitter.target);
        abi::emit_load_int_immediate(ctx.emitter, value, 1);
        abi::emit_store_reg_to_symbol(ctx.emitter, value, &cell, 0);
        return Ok(());
    }
    let location = unit.map(|unit| {
        let line = inst.span.map_or(0, |span| span.line);
        (unit.canonical_path.display().to_string(), line)
    });
    // php names a function with its parameter list marker.
    let shown = if *kind == crate::parser::ast::ClassLikeKind::Function { format!("{name}()") } else { name.clone() };
    let name = &shown;
    let message = match location {
        Some((file, line)) => format!(
            "Fatal error: Cannot redeclare {noun} {name} (previously declared in {file}:{line}) in {file} on line {line}\n"
        ),
        None => format!("Fatal error: Cannot redeclare {noun} {name}\n"),
    };

    let active = ctx.next_label("classlike_activate_already_active");
    let done = ctx.next_label("classlike_activate_done");
    let value = abi::temp_int_reg(ctx.emitter.target);
    abi::emit_load_symbol_to_reg(ctx.emitter, value, &cell, 0);
    // The early event (dummy site) is php-src binding a class while compiling its file: a bind
    // that fails because the name is taken is silent, and the declaration statement is where the
    // redeclaration fatals. It raises a clear cell to 2 ("bound early, statement pending") and
    // leaves a raised one alone; the statement event consumes a 2 and fatals on a 1.
    if activation.site == crate::span::Span::dummy() {
        match ctx.emitter.target.arch {
            Arch::AArch64 => {
                ctx.emitter.instruction(&format!("cbnz {}, {}", value, done));  // already declared: the failed early bind is silent
            }
            Arch::X86_64 => {
                ctx.emitter.instruction(&format!("test {}, {}", value, value)); // is the name already declared?
                ctx.emitter.instruction(&format!("jne {}", done));              // already declared: the failed early bind is silent
            }
        }
        abi::emit_load_int_immediate(ctx.emitter, value, 2);
        abi::emit_store_reg_to_symbol(ctx.emitter, value, &cell, 0);
        ctx.emitter.label(&active);
        ctx.emitter.label(&done);
        return Ok(());
    }
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            ctx.emitter.instruction(&format!("cmp {}, #1", value));             // a cell at 1 was raised by a completed declaration
            ctx.emitter.instruction(&format!("b.eq {}", active));               // so this is a redeclaration
        }
        Arch::X86_64 => {
            ctx.emitter.instruction(&format!("cmp {}, 1", value));              // a cell at 1 was raised by a completed declaration
            ctx.emitter.instruction(&format!("je {}", active));                 // so this is a redeclaration
        }
    }
    abi::emit_load_int_immediate(ctx.emitter, value, 1);
    abi::emit_store_reg_to_symbol(ctx.emitter, value, &cell, 0);
    abi::emit_jump(ctx.emitter, &done);

    ctx.emitter.label(&active);
    super::objects::emit_fatal_message(ctx, message.as_bytes());
    ctx.emitter.label(&done);
    Ok(())
}
