//! Purpose:
//! Emits request boundaries for an application-owned PHP heap without bulk reclamation.
//!
//! Called from:
//! - `super::emit_web_reset()` for application lifecycle builds only.
//!
//! Key details:
//! - Application globals and statics remain ordinary owning roots.
//! - Each request detaches its superglobals before releasing them.
//! - Resumable cleanup finishes every release before propagating a destructor exception.
//! - Cycle collection at the request end follows the automatic safe-point budget, as php does.

use super::*;
use crate::codegen_support::runtime::CleanupScope as Scope;

mod resources;
mod ambient;
mod ctx_reset;
mod shutdown;
mod roots;

/// Emits the adapter's three native no-argument boundary functions.
pub(super) fn emit(emitter: &mut Emitter, module: &Module, data: &DataSection) {
    roots::emit(emitter, module, data);
    let visited = emitter.target.extern_symbol("__elephc_web_gc_visited");
    emitter.label_global(&visited);
    abi::emit_load_symbol_to_reg(emitter, abi::int_result_reg(emitter), "_gc_candidates_visited", 0);
    let proof_count = if emitter.target.arch == Arch::AArch64 { "x9" } else { "r10" };
    abi::emit_load_symbol_to_reg(emitter, proof_count, "_gc_proofs_visited", 0);
    emitter.instruction(if emitter.target.arch == Arch::AArch64 { "add x0, x0, x9" } else { "add rax, r10" }); // include cache construction and current-path validation in measured GC work
    abi::emit_return(emitter);
    let cost = emitter.target.extern_symbol("__elephc_web_gc_rebuild_cost");
    emitter.label_global(&cost);
    abi::emit_load_symbol_to_reg(emitter, abi::int_result_reg(emitter), "_gc_proofs_cost", 0);
    abi::emit_return(emitter);
    let arm = emitter.target.extern_symbol("__elephc_web_gc_collect_at_request_end");
    emitter.label_global(&arm);
    abi::emit_store_imm_to_symbol(emitter, "_gc_request_end_collect", 0, 1);
    abi::emit_load_int_immediate(emitter, abi::int_result_reg(emitter), 0);
    abi::emit_return(emitter);
    let cache = emitter.target.extern_symbol("elephc_web_application_cache_roots");
    emitter.label_global(&cache);
    abi::emit_frame_prologue(emitter, 16);
    abi::emit_call_label(emitter, "__rt_gc_proofs_refresh");
    abi::emit_call_label(emitter, "__rt_gc_clear_candidate_anchors");
    abi::emit_store_zero_to_symbol(emitter, "_gc_candidates_gathering", 0);
    abi::emit_frame_restore(emitter, 16);
    abi::emit_return(emitter);
    resources::emit(emitter);
    ambient::emit(emitter);
    emitter.blank();
    let begin = emitter.target.extern_symbol("elephc_web_application_request_begin");
    emitter.label_global(&begin);
    abi::emit_frame_prologue(emitter, RESET_FRAME_SIZE);
    abi::emit_call_label(emitter, "__rt_web_ambient_reset");
    ctx_reset::emit(emitter, module, data);
    // -- arm the fatal-error hook for this request: a fatal now ends the request, not the worker --
    let fatal_entry = crate::names::function_symbol(crate::web_prelude::application::FATAL);
    abi::emit_symbol_address(emitter, abi::int_result_reg(emitter), &fatal_entry);
    abi::emit_store_reg_to_symbol(emitter, abi::int_result_reg(emitter), "_web_fatal_unwind_slot", 0);
    // -- put back the call-stack floor a stack-overflow fatal lowered to unwind --
    abi::emit_load_symbol_to_reg(emitter, abi::int_result_reg(emitter), "_stack_limit_main", 0);
    abi::emit_store_reg_to_symbol(emitter, abi::int_result_reg(emitter), "_stack_limit", 0);
    // -- every request starts at the startup include_path, max_execution_time and assertion
    // directives, as the mbstring settings below do; an application lifecycle never arms the
    // time limit's timer --
    abi::emit_call_label(emitter, "__rt_include_path_release");
    abi::emit_call_label(emitter, "__rt_time_limit_release");
    abi::emit_call_label(emitter, "__rt_assert_reset");
    crate::codegen::pcre_ini::emit_reset(emitter, module);
    // -- restore scalar request controls without disturbing application ownership or active catches --
    for symbol in [
        "_json_active_flags", "_json_active_depth", "_json_indent_depth",
        "_json_validate_idx", "_json_validate_ptr", "_json_validate_len",
        "_json_decode_assoc", "_json_error_source_ptr", "_json_error_source_len",
        "_json_error_candidate_ptr", "_json_error_location_active", "_json_last_error",
        "_preg_last_error", "_preg_exec_error",
        "_json_error_line", "_json_error_column", "_json_error_scan_count", "_json_error_scan_bytes",
        "_ser_value_counter", "_ser_legacy_active", "_unser_legacy_active",
        "_ser_obj_count", "_unser_count", "_unser_active",
        "_http_active_host_ptr", "_http_active_proxy_ptr",
        // Output of an earlier request must not make `headers_sent()` true for this one
        // (php starts each request with no output sent).
        "_headers_sent", "_output_start_line", "_output_start_file_len",
    ] {
        abi::emit_store_zero_to_symbol(emitter, symbol, 0);
    }
    abi::emit_store_imm_to_symbol(emitter, "_gc_enabled", 0, 1);
    emit_date_errors_reset(emitter, module);
    if module.required_runtime_features.mbstring || module.required_runtime_features.eval_bridge {
        abi::emit_call_label(emitter, "__rt_mbstring_request_reset");
    }
    if module.required_runtime_features.eval_bridge {
        let restart = emitter.target.extern_symbol("__elephc_eval_opcache_apply_restart");
        abi::emit_call_label(emitter, &restart);
    }
    emit_concat_offset_reset(emitter);
    abi::emit_call_label(emitter, "__rt_gc_request_start");
    abi::emit_frame_restore(emitter, RESET_FRAME_SIZE);
    abi::emit_return(emitter);

    let end = emitter.target.extern_symbol("elephc_web_application_request_end");
    emitter.label_global(&end);
    abi::emit_frame_prologue(emitter, 64);
    // -- the request is over: a fatal error from here on (worker shutdown) ends the process --
    abi::emit_store_zero_to_symbol(emitter, "_web_fatal_unwind_slot", 0);
    let cleanup = Scope { arm: 0, x86: 16 };
    cleanup.begin(emitter);
    cleanup.call(emitter, "__rt_ob_flush_all", false);
    cleanup.call(emitter, "__rt_web_ambient_reset", false);
    for name in superglobals::SUPERGLOBALS {
        let symbol = ir_global_symbol(name);
        if superglobals::uses_shared_ref_cell(module, name) {
            emit_shared_superglobal_reset(emitter, cleanup, &symbol);
            continue;
        }
        abi::emit_load_symbol_to_reg(emitter, abi::int_result_reg(emitter), &symbol, 0);
        abi::store_at_offset(emitter, abi::int_result_reg(emitter), 24);
        // Keep every typed Hash slot valid while destructors can read or write superglobals.
        abi::emit_load_int_immediate(emitter, abi::int_arg_reg_name(emitter.target, 0), 0);
        abi::emit_load_int_immediate(emitter, abi::int_arg_reg_name(emitter.target, 1), 7);
        abi::emit_call_label(emitter, "__rt_hash_new");
        abi::emit_store_reg_to_symbol(emitter, abi::int_result_reg(emitter), &symbol, 0);
        abi::load_at_offset(emitter, abi::int_result_reg(emitter), 24);
        cleanup.call(emitter, "__rt_decref_hash", false);
    }
    for symbol in ["_cstr_base", "_cstr2_base", "_print_r_ptr"] {
        abi::emit_load_symbol_to_reg(emitter, abi::int_result_reg(emitter), symbol, 0);
        abi::emit_store_zero_to_symbol(emitter, symbol, 0);
        cleanup.call(emitter, "__rt_heap_free_safe", false);
    }
    emit_cstr_buffer_reset(emitter);
    emit_print_r_capture_reset(emitter);
    emit_output_buffer_reset(emitter);
    // Collector callbacks need the real owner graph after every request root is detached.
    cleanup.finish(emitter);
    // php's long-running workers never collect per request: the collector runs when its root
    // buffer fills. The request end is one more automatic safe point on the shared budget
    // (`GC_SAFEPOINT_THRESHOLD` safe points or the live-byte growth limit), not a forced pass.
    // A diagnostic extern (`__elephc_web_gc_collect_at_request_end`) arms a one-shot forced pass
    // so fixtures can pin the collection at their own request boundary.
    abi::emit_load_symbol_to_reg(emitter, abi::int_result_reg(emitter), "_gc_request_end_collect", 0);
    abi::emit_branch_if_int_result_zero(emitter, "__rt_web_application_request_end_budgeted");
    abi::emit_store_zero_to_symbol(emitter, "_gc_request_end_collect", 0);
    cleanup.call(emitter, "__rt_gc_collect_cycles_explicit", false);
    abi::emit_jump(emitter, "__rt_web_application_request_end_collected");
    emitter.label("__rt_web_application_request_end_budgeted");
    cleanup.call(emitter, "__rt_gc_collect_cycles_budgeted", false);
    emitter.label("__rt_web_application_request_end_collected");
    cleanup.call(emitter, "__rt_gc_proofs_refresh_pending", false);
    cleanup.call(emitter, "__rt_web_inventory_prune", false);
    if module.extern_decls.iter().any(|d| d.name == "elephc_pg_ini_boot") {
        let pg_end = emitter.target.extern_symbol("elephc_pg_request_end");
        cleanup.call(emitter, &pg_end, false);
    }
    // Intl keeps a default locale and a last-error text per worker thread; drop both after the
    // destructors ran so nothing of this request is visible to the next one.
    if crate::codegen::frame::module_links_intl_bridge(module) {
        let intl_reset = emitter.target.extern_symbol("elephc_intl_request_reset");
        cleanup.call(emitter, &intl_reset, false);
    }
    cleanup.finish(emitter);
    let done = "__rt_web_application_request_clean";
    abi::emit_branch_if_int_result_zero(emitter, done);
    abi::emit_frame_restore(emitter, 64);
    abi::emit_jump(emitter, "__rt_throw_current");
    emitter.label(done);
    emit_concat_offset_reset(emitter);
    abi::emit_frame_restore(emitter, 64);
    abi::emit_return(emitter);

    shutdown::emit(emitter, module, data);
}

/// Clears `DateTime::getLastErrors()`, which php forgets at each request end. The slot is an
/// application static, so nothing else would drop it between requests.
fn emit_date_errors_reset(emitter: &mut Emitter, module: &Module) {
    let slot = crate::names::static_property_symbol("DateTime", "lastErrors");
    let (statics, _) = crate::codegen::runtime_metadata::static_properties_hosting_last(module);
    if !statics.iter().any(|(symbol, _)| *symbol == slot) {
        return;
    }
    abi::emit_load_symbol_to_reg(emitter, abi::int_result_reg(emitter), &slot, 0);
    abi::emit_store_zero_to_symbol(emitter, &slot, 0);
    abi::emit_store_zero_to_symbol(emitter, &slot, 8);
    abi::emit_call_label(emitter, "__rt_heap_free_safe");
}

/// Replaces a shared-ref-cell superglobal with a fresh empty hash in a fresh cell, then
/// releases the previous cell through the protected cleanup path.
///
/// A superglobal bound by reference (`&$_SESSION` in Symfony's GenericRuntime or
/// NativeSessionStorage) lives in a `GLOBAL_REF_CELL_HEAP_KIND` cell rather than a bare hash
/// pointer. Releasing it as a hash decremented and deep-freed the cell as if it were a hash table.
/// Destructors still see a valid empty array because the symbol is replaced before the old cell is
/// released.
fn emit_shared_superglobal_reset(emitter: &mut Emitter, cleanup: Scope, symbol: &str) {
    let result = abi::int_result_reg(emitter).to_string();
    abi::emit_load_symbol_to_reg(emitter, &result, symbol, 0);
    abi::store_at_offset(emitter, &result, 24);
    // Build the replacement empty hash before the new cell owns it.
    abi::emit_load_int_immediate(emitter, abi::int_arg_reg_name(emitter.target, 0), 0);
    abi::emit_load_int_immediate(emitter, abi::int_arg_reg_name(emitter.target, 1), 7);
    abi::emit_call_label(emitter, "__rt_hash_new");
    abi::emit_push_reg(emitter, &result);
    // Allocate and stamp the fresh 16-byte global ref cell.
    abi::emit_load_int_immediate(emitter, &result, 16);
    abi::emit_call_label(emitter, "__rt_heap_alloc");
    let kind_reg = abi::secondary_scratch_reg(emitter).to_string();
    let kind_word = match emitter.target.arch {
        Arch::AArch64 => crate::codegen_support::sentinels::GLOBAL_REF_CELL_HEAP_KIND as i64,
        Arch::X86_64 => crate::codegen_support::sentinels::x86_64_heap_kind_word(
            crate::codegen_support::sentinels::GLOBAL_REF_CELL_HEAP_KIND.into(),
        ) as i64,
    };
    abi::emit_load_int_immediate(emitter, &kind_reg, kind_word);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction(&format!("str {}, [{}, #-8]", kind_reg, result)); // stamp the global-cell heap kind
        }
        Arch::X86_64 => {
            emitter.instruction(&format!("mov QWORD PTR [{} - 8], {}", result, kind_reg)); // stamp the global-cell heap kind
        }
    }
    abi::emit_store_zero_to_address(emitter, &result, 0);
    abi::emit_store_zero_to_address(emitter, &result, 8);
    abi::emit_store_reg_to_symbol(emitter, &result, symbol, 0);
    // Move the pushed hash into the cell's boxed payload and release the caller's hash owner.
    // The internal helper takes the cell in the result register and the hash in x1/rdi.
    let hash_reg = match emitter.target.arch {
        Arch::AArch64 => "x1",
        Arch::X86_64 => "rdi",
    };
    abi::emit_pop_reg(emitter, hash_reg);
    abi::emit_call_label(emitter, "__rt_shared_cell_hash_store");
    // Release the previous cell with the protected cleanup boundary.
    abi::load_at_offset(emitter, &result, 24);
    cleanup.call(emitter, "__rt_global_ref_cell_decref", false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::platform::Target;

    /// Native callback owners retire after PHP and resource destructors on every supported ABI.
    #[test]
    fn application_shutdown_releases_extern_callbacks_after_resources() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let target = Target::parse(name).unwrap();
            let mut module = Module::new(target);
            module.extern_decls.push(crate::ir::ExternDecl {
                name: "signal".into(),
                params: vec![crate::ir::ExternParamDecl {
                    name: "handler".into(),
                    ir_type: crate::ir::IrType::I64,
                    php_type: PhpType::Callable,
                    abi: crate::types::ExternAbiType::Callable,
                }],
                return_type: crate::ir::IrType::I64,
                return_php_type: PhpType::Int,
                return_abi: crate::types::ExternAbiType::INT64,
                link_libs: vec![],
            });
            module.data.global_names.push("probe".into());
            let mut data = DataSection::new();
            data.add_comm(ir_global_symbol("probe"), 8);
            let mut emitter = Emitter::new(target);
            emit(&mut emitter, &module, &data);
            let assembly = emitter.output();
            let entry = assembly.find(&format!("{}:\n", target.extern_symbol("elephc_web_application_shutdown_cleanup"))).unwrap();
            let shutdown = &assembly[entry..];
            let release = shutdown.find(crate::codegen::frame::EXTERN_CALLBACK_RELEASE_LABEL).unwrap();
            let global = shutdown.find(&ir_global_symbol("probe")).unwrap();
            let resources = shutdown.find("__rt_stream_registry_cleanup").unwrap();
            assert!(global < resources && resources < release, "{name}: {shutdown}");
            let released = &shutdown[release..];
            let collect = released.find("__rt_gc_collect_cycles_explicit").unwrap();
            let prune = released.find("__rt_web_inventory_prune").unwrap();
            assert!(collect < prune, "{name}: {released}");
        }
    }

    /// Shutdown clears an ordinary global's single 8-byte slot without touching the next symbol.
    #[test]
    fn application_shutdown_never_writes_past_an_eight_byte_global() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let target = Target::parse(name).unwrap();
            let mut module = Module::new(target);
            module.data.global_names.push("probe".into());
            let mut data = DataSection::new();
            data.add_comm(ir_global_symbol("probe"), 8);
            let mut emitter = Emitter::new(target);
            emit(&mut emitter, &module, &data);
            let assembly = emitter.output();
            let entry = assembly.find(&format!("{}:\n", target.extern_symbol("elephc_web_application_shutdown_cleanup"))).unwrap();
            let shutdown = &assembly[entry..];
            let global = shutdown.find(&ir_global_symbol("probe")).unwrap();
            let end = shutdown[global..].find("__rt_cleanup_call").map_or(shutdown.len(), |at| global + at);
            let body = &shutdown[global..end];
            assert!(!body.contains("#8]") && !body.contains("+ 8]") && !body.contains("+8]"), "{name}: {body}");
        }
    }

    /// A linked PgSql worker cleans pooled connections after PHP destructors have run.
    #[test]
    fn application_request_retires_pgsql_transactions_on_every_target() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let target = Target::parse(name).unwrap();
            let mut module = Module::new(target);
            module.extern_decls.push(crate::ir::ExternDecl {
                name: "elephc_pg_ini_boot".into(),
                params: vec![],
                return_type: crate::ir::IrType::I64,
                return_php_type: PhpType::Int,
                return_abi: crate::types::ExternAbiType::INT64,
                link_libs: vec!["elephc_pgsql".into()],
            });
            let mut emitter = Emitter::new(target);
            emit(&mut emitter, &module, &DataSection::new());
            let assembly = emitter.output();
            let begin = assembly.find(&format!("{}:\n", target.extern_symbol("elephc_web_application_request_end"))).unwrap();
            let request = &assembly[begin..];
            let collect = request.find("__rt_gc_collect_cycles_budgeted").unwrap();
            let pg_end = request.find(&target.extern_symbol("elephc_pg_request_end")).unwrap();
            assert!(pg_end > collect, "{name}");
        }
    }

    /// A worker linking the Intl bridge resets its per-thread Intl state at request end, after
    /// the destructors ran, and an Intl-free worker never references the reset symbol.
    #[test]
    fn application_request_resets_intl_state_on_every_target() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let target = Target::parse(name).unwrap();
            let reset = target.extern_symbol("elephc_intl_request_reset");
            let mut module = Module::new(target);
            module.extern_decls.push(crate::ir::ExternDecl {
                name: "elephc_intl_open".into(),
                params: vec![],
                return_type: crate::ir::IrType::I64,
                return_php_type: PhpType::Int,
                return_abi: crate::types::ExternAbiType::INT64,
                link_libs: vec!["elephc_intl".into()],
            });
            let mut emitter = Emitter::new(target);
            emit(&mut emitter, &module, &DataSection::new());
            let assembly = emitter.output();
            let begin = assembly.find(&format!("{}:\n", target.extern_symbol("elephc_web_application_request_end"))).unwrap();
            let request = &assembly[begin..];
            let collect = request.find("__rt_gc_collect_cycles_budgeted").unwrap();
            let at = request.find(&reset).unwrap_or_else(|| panic!("{name}: reset not emitted"));
            assert!(at > collect, "{name}");

            let mut plain = Emitter::new(target);
            emit(&mut plain, &Module::new(target), &DataSection::new());
            assert!(!plain.output().contains(&reset), "{name}: an Intl-free worker must not link the reset");
        }
    }

    /// A boxed Mixed IR global is an eight byte `.comm`, so its release must not store at offset
    /// eight: that word belongs to whichever symbol the linker placed next, independent of order.
    #[test]
    fn application_shutdown_global_release_stores_only_its_own_word() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let target = Target::parse(name).unwrap();
            let mut module = Module::new(target);
            module.data.global_names.push("probe".into());
            let mut data = DataSection::new();
            data.add_comm(ir_global_symbol("probe"), 8);
            let mut emitter = Emitter::new(target);
            emit(&mut emitter, &module, &data);
            let assembly = emitter.output();
            let entry = assembly.find(&format!("{}:\n", target.extern_symbol("elephc_web_application_shutdown_cleanup"))).unwrap();
            let shutdown = &assembly[entry..];
            let start = shutdown.find(&ir_global_symbol("probe")).unwrap();
            let release = &shutdown[start..];
            let release = &release[..release.find("__rt_cleanup_call").unwrap()];
            for second_word in ["#8]", "#0x8]", "+ 8]", "+8]"] {
                assert!(!release.contains(second_word), "{name}: the global release writes {second_word}\n{release}");
            }
        }
    }

    /// Every supported ABI retains the arena and emits protected cleanup before cycle collection.
    #[test]
    fn application_boundaries_preserve_heap_on_every_target() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let target = Target::parse(name).unwrap();
            let mut emitter = Emitter::new(target);
            emit(&mut emitter, &Module::new(target), &DataSection::new());
            let assembly = emitter.output();
            let begin = assembly.find(&format!("{}:\n", target.extern_symbol("elephc_web_application_request_begin"))).unwrap();
            let end = assembly.find(&format!("{}:\n", target.extern_symbol("elephc_web_application_shutdown_cleanup"))).unwrap();
            let request = &assembly[begin..end];
            assert!(!request.contains("_heap_off"), "{name}");
            assert!(!request.contains("_heap_free_list"), "{name}");
            assert!(!request.contains("_gc_live"), "{name}");
            assert!(request.contains("__rt_cleanup_call"), "{name}");
            assert!(request.find("__rt_decref_hash").unwrap() < request.find("__rt_gc_collect_cycles_budgeted").unwrap(), "{name}");
            assert!(request.contains("__rt_gc_collect_cycles_explicit"), "{name}: the armed diagnostic pass");
            assert!(request.contains("_gc_request_end_collect"), "{name}: the one-shot arm flag");
            assert!(request.contains("__rt_web_inventory_prune"), "{name}");
            let cleanup = assembly.find(&format!("{}:\n", target.extern_symbol("elephc_web_application_request_end"))).unwrap();
            let cleanup = &assembly[cleanup..end];
            let capture = &cleanup[cleanup.find("_print_r_ptr").unwrap()..];
            assert!(capture.find("__rt_heap_free_safe").unwrap() < capture.find("_print_r_cap").unwrap(),
                "{name}: the growable capture must be freed before resetting its capacity");
            assert!(!cleanup.contains("_print_r_base"), "{name}: removed print_r buffer symbol");
        }
    }
    /// Verifies a reference-bound superglobal is reset through its global ref cell instead of
    /// being deep-freed as a hash table.
    #[test]
    fn application_shared_superglobal_resets_through_global_ref_cell() {
        let source = r#"<?php $sessionRef = &$_SESSION;"#;
        let target = Target::parse("macos-aarch64").unwrap();
        let module = crate::ir_lower::tests::lower_source_at_for_target(
            source,
            std::path::Path::new("main.php"),
            std::path::Path::new("."),
            target,
        );
        let mut emitter = Emitter::new(target);
        emit(&mut emitter, &module, &DataSection::new());
        let assembly = emitter.output();
        assert!(assembly.contains("__rt_global_ref_cell_decref"), "shared cell release missing");
        assert!(assembly.contains("__rt_shared_cell_hash_store"), "fresh cell hash store missing");
    }

    /// Verifies application roots and shutdown skip eval-only global names that have no native
    /// storage, while still visiting a real global that does.
    #[test]
    fn application_roots_and_shutdown_skip_eval_only_globals_without_storage() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let target = Target::parse(name).unwrap();
            let mut module = Module::new(target);
            module.data.global_names.push("EVAL_ONLY".into());
            module.data.global_names.push("real_global".into());
            let mut data = DataSection::new();
            data.add_comm(ir_global_symbol("real_global"), 8);
            let mut emitter = Emitter::new(target);
            emit(&mut emitter, &module, &data);
            let assembly = emitter.output();
            assert!(
                !assembly.contains(&ir_global_symbol("EVAL_ONLY")),
                "{name}: eval-only constant referenced without storage"
            );
            assert!(
                assembly.contains(&ir_global_symbol("real_global")),
                "{name}: real global missing from application boundaries"
            );
        }
    }

}
