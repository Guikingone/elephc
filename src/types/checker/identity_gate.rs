//! Purpose:
//! In-process identity gate for checker restart strategies: runs the active strategy and the
//! reference full restart on the same program and compares the complete `CheckResult`.
//!
//! Called from:
//! - `crate::types::checker::check_types_on_compiler_stack`, when `ELEPHC_CHECK_GATE` is set.
//!
//! Key details:
//! - The comparison covers everything `CheckResult` carries (types, signatures, warnings and
//!   diagnostics in order, widened references, guard sites), through its `Debug` text.
//! - Hash-map iteration order may legitimately differ between strategies that reach the same
//!   contents by different histories, so a text difference is retried as a multiset of lines,
//!   with the order-sensitive parts (warnings, errors) still compared exactly.
//! - A difference panics in debug builds and is reported on stderr in release builds.

use crate::errors::CompileError;
use crate::types::CheckResult;

/// Whether the gate was requested through the environment.
pub(super) fn enabled() -> bool {
    #[cfg(test)]
    {
        if FORCE_GATE.with(|force| force.get()) {
            return true;
        }
        if GATE_OFF.with(|off| off.get()) {
            return false;
        }
    }
    match std::env::var("ELEPHC_CHECK_GATE") {
        // The gate doubles the check, which costs about a quarter more CPU on a codegen subset:
        // it is opt-in (`ELEPHC_CHECK_GATE=1`), and `warm_restart_gate_tests` always runs it over
        // the examples and the exception-heavy fixtures.
        Ok(value) => value != "0",
        Err(_) => false,
    }
}

/// Turns the gate on for the current test thread only, without touching the process environment.
#[cfg(test)]
pub(crate) fn force_on_this_thread() {
    FORCE_GATE.with(|force| force.set(true));
}

/// Turns the gate off for the current test thread, for a test that counts the work of one check.
#[cfg(test)]
pub(crate) fn force_off_this_thread() {
    GATE_OFF.with(|off| off.set(true));
}

#[cfg(test)]
thread_local! {
    static GATE_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FORCE_GATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Debug text of a result with the synthetic span lines made comparable.
///
/// Synthetic nodes take lines from a process-wide counter that two checks of one program do not
/// share, so a value of one million or more only says "synthetic", never which one.
fn comparable_text(result: &CheckResult) -> String {
    format!("{result:#?}")
        .lines()
        .map(|line| match line.split_once("line: ") {
            Some((head, tail))
                if tail.trim_end_matches(',').parse::<u64>().is_ok_and(|n| n >= 1_000_000) =>
            {
                format!("{head}line: SYNTHETIC,")
            }
            _ => line.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// Table entries the last rescue dropped (active plus reference), for the verbose report.
static RESCUED_ENTRIES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

// Number of gate comparisons made on this thread, so tests can see that the gate really ran.
#[cfg(test)]
thread_local! {
    pub(crate) static GATE_COMPARISONS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Describes the first difference between two results, or `None` when they are identical.
pub(super) fn first_difference(
    active: &Result<CheckResult, CompileError>,
    reference: &Result<CheckResult, CompileError>,
) -> Option<String> {
    match (active, reference) {
        (Ok(left), Ok(right)) => {
            let (left_text, right_text) = (comparable_text(left), comparable_text(right));
            if left_text == right_text {
                return None;
            }
            if format!("{:?}", left.warnings) != format!("{:?}", right.warnings) {
                return Some("warnings differ (content or order)".to_string());
            }
            let mut left_lines: Vec<&str> = left_text.lines().collect();
            let mut right_lines: Vec<&str> = right_text.lines().collect();
            left_lines.sort_unstable();
            right_lines.sort_unstable();
            if left_lines == right_lines {
                // Same facts in another order, which hash-map iteration allows.
                return None;
            }
            let differing = left_lines.iter().zip(right_lines.iter()).find(|(l, r)| l != r);
            Some(format!("CheckResult differs: {:?}", differing))
        }
        (Err(left), Err(right)) => {
            let (left_text, right_text) = (format!("{:?}", left.flatten()), format!("{:?}", right.flatten()));
            (left_text != right_text).then(|| format!("diagnostics differ:\n{left_text}\nvs\n{right_text}"))
        }
        (Ok(_), Err(_)) => Some("active strategy accepted a program the reference refused".to_string()),
        (Err(_), Ok(_)) => Some("active strategy refused a program the reference accepted".to_string()),
    }
}

/// Compares both results and reports a difference: a panic with `debug_assertions`, stderr otherwise.
pub(super) fn assert_identical(
    active: &Result<CheckResult, CompileError>,
    reference: &Result<CheckResult, CompileError>,
    program: &crate::parser::ast::Program,
) {
    #[cfg(test)]
    GATE_COMPARISONS.with(|count| count.set(count.get() + 1));
    if let Some(difference) = first_difference(active, reference) {
        if let (Ok(left), Ok(right)) = (active, reference) {
            if equal_without_walk_local_entries(left, right, program) {
                if std::env::var_os("ELEPHC_CHECK_GATE_VERBOSE").is_some() {
                    eprintln!("[elephc-check-gate] rescued: equal once {} entries keyed by spans a walk minted are dropped: {difference}",
                        RESCUED_ENTRIES.load(std::sync::atomic::Ordering::Relaxed));
                }
                return;
            }
        }
        if let (Some(dir), Ok(left), Ok(right)) =
            (std::env::var_os("ELEPHC_CHECK_GATE_DUMP"), active, reference)
        {
            let dir = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("active.txt"), comparable_text(left));
            let _ = std::fs::write(dir.join("reference.txt"), comparable_text(right));
        }
        let message = format!("[elephc-check-gate] restart strategy diverged from the full restart: {difference}");
        if cfg!(debug_assertions) {
            panic!("{message}");
        }
        eprintln!("{message}");
    }
}

/// Synthetic span lines the program itself carries, found in its `Debug` text.
fn program_synthetic_lines(program: &crate::parser::ast::Program) -> std::collections::HashSet<u64> {
    let mut lines = std::collections::HashSet::new();
    for line in format!("{program:#?}").lines() {
        if let Some((_, tail)) = line.split_once("line: ") {
            if let Ok(number) = tail.trim_end_matches(',').parse::<u64>() {
                if number >= 1_000_000 {
                    lines.insert(number);
                }
            }
        }
    }
    lines
}

/// The result text with the synthetic spans the check itself minted collapsed and every table
/// entry keyed by one dropped: no later phase can look such an entry up, and a body walked again
/// mints new ones, so their number says how often a body was walked, not what it computed.
fn text_without_walk_local_entries(
    result: &CheckResult,
    program_lines: &std::collections::HashSet<u64>,
) -> (Vec<String>, usize) {
    let text = format!("{result:#?}");
    let mut dropped = 0usize;
    let mut out: Vec<String> = Vec::new();
    let mut block: Vec<String> = Vec::new();
    let mut in_block = false;
    let mut walk_local = false;
    for line in text.lines() {
        let mut line = line.to_string();
        if let Some((head, tail)) = line.split_once("line: ") {
            if let Ok(number) = tail.trim_end_matches(',').parse::<u64>() {
                if number >= 1_000_000 && !program_lines.contains(&number) {
                    walk_local = true;
                    line = format!("{head}line: SYNTHETIC,");
                }
            }
        }
        if !in_block && (line == "        (" || line == "        Span {") {
            in_block = true;
            walk_local = false;
            block.clear();
            block.push(line);
            continue;
        }
        if in_block {
            let closes = line.starts_with("        )") || line.starts_with("        }");
            let opens = line.ends_with('(') || line.ends_with('{');
            block.push(line);
            if closes && !opens {
                in_block = false;
                if !walk_local {
                    out.append(&mut block);
                } else {
                    dropped += 1;
                }
                block.clear();
            }
            continue;
        }
        out.push(line);
    }
    out.append(&mut block);
    (out, dropped)
}

/// Whether two results differ only in table entries keyed by spans a walk minted.
fn equal_without_walk_local_entries(
    left: &CheckResult,
    right: &CheckResult,
    program: &crate::parser::ast::Program,
) -> bool {
    let program_lines = program_synthetic_lines(program);
    let (mut left_lines, left_dropped) = text_without_walk_local_entries(left, &program_lines);
    let (mut right_lines, right_dropped) = text_without_walk_local_entries(right, &program_lines);
    RESCUED_ENTRIES.store(left_dropped + right_dropped, std::sync::atomic::Ordering::Relaxed);
    left_lines.sort_unstable();
    right_lines.sort_unstable();
    left_lines == right_lines
}
