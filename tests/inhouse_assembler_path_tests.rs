//! Purpose:
//! Keeps ordinary programs on the in-tree self-cut assembly path, and checks that it and the
//! analysed split with the system assembler give the same program.
//!
//! Called from:
//! - `cargo test --test inhouse_assembler_path_tests` through Rust's test harness.
//!
//! Key details:
//! - macOS AArch64 only: the in-tree assembler serves no other target.
//! - A directive the assembler does not know only shows as a fallback note, so the note is what
//!   fails the test.

#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::{Path, PathBuf};
use std::process::Command;

/// A program with packed layouts, class and reference-property data tables and string data.
const PROGRAM: &str = r#"<?php
packed class Vec2 { public float $x; public float $y; }
class Node { public array $items = []; public ?Node $next = null; public function __toString(): string { return "node"; } }
buffer<Vec2> $points = buffer_new<Vec2>(2);
$points[1]->x = 2.5;
$head = new Node; $head->next = new Node; $ref = &$head->next->items; $ref[] = "a";
echo $head, " ", count($head->next->items), " ", $points[1]->x, " ", json_encode(["k" => 1]), "\n";
"#;

/// Builds `PROGRAM` in a fresh directory with `flags` and `env`; returns the directory and the
/// build's combined output.
fn build(name: &str, flags: &[&str], env: &[(&str, &str)]) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("elephc-asm-path-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.php"), PROGRAM).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_elephc"))
        .args(["build", "--timings"])
        .args(flags)
        .arg("main.php")
        .current_dir(&dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("ELEPHC_ASM_JOBS", "4")
        .envs(env.iter().copied())
        .output()
        .expect("failed to spawn elephc");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "build failed: {text}");
    (dir, text)
}

/// The names the linked program defines, without the split's own renamed temporaries.
fn symbols(binary: &Path) -> Vec<String> {
    let output = Command::new("nm").args(["-jU"]).arg(binary).output().unwrap();
    assert!(output.status.success());
    let mut names: Vec<String> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter(|name| !name.starts_with('L') && !name.contains("_elephc_xslice_") && !name.starts_with("ltmp"))
        .map(str::to_string)
        .collect();
    names.sort();
    names.dedup();
    names
}

/// A console and a web build of an ordinary program stay on the self-cut path.
#[test]
fn ordinary_programs_assemble_on_the_self_cut_path() {
    for (name, flags) in [("console", &[][..]), ("web", &["--web"][..])] {
        let (dir, log) = build(name, flags, &[]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!log.contains("self-cut assembly not used"), "{name}: {log}");
        assert!(log.contains("in-tree, self-cut"), "{name}: {log}");
    }
}

/// The self-cut path and the analysed split over the system assembler link the same symbols into
/// programs that print the same.
#[test]
fn both_assembly_paths_give_the_same_program() {
    let (ours, ours_log) = build("ours", &[], &[]);
    let (theirs, theirs_log) = build("theirs", &[], &[("ELEPHC_ASM", "system")]);
    assert!(ours_log.contains("in-tree, self-cut"), "{ours_log}");
    assert!(!theirs_log.contains("in-tree, self-cut"), "{theirs_log}");
    let run = |dir: &Path| {
        let output = Command::new(dir.join("main")).output().unwrap();
        (output.status.code(), String::from_utf8_lossy(&output.stdout).into_owned())
    };
    assert_eq!(run(&ours), run(&theirs));
    assert_eq!(run(&ours), (Some(0), "node 1 2.5 {\"k\":1}\n".to_string()));
    assert_eq!(symbols(&ours.join("main")), symbols(&theirs.join("main")));
    let _ = std::fs::remove_dir_all(&ours);
    let _ = std::fs::remove_dir_all(&theirs);
}
