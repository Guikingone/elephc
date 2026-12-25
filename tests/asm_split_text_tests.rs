//! Purpose:
//! Checks that splitting a listing never reads or rewrites what a PHP string literal says.
//!
//! Called from:
//! - `cargo test --test asm_split_text_tests` through Rust's test harness.
//!
//! Key details:
//! - macOS AArch64 only: the only target whose listing is split.
//! - The strings spell numeric references, a temporary, a label and comment markers; both the
//!   sliced build and the whole assembly must print them unchanged.

#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::process::Command;

/// Strings that look like pieces of assembly, printed by functions spread over the listing.
const PROGRAM: &str = r##"<?php
function a(): string { return "3b 1f 2b 1b 964f"; }
function b(): string { return "Ltmp1: _fn_x: _main_a@PAGE \"3b\" ; 4b // 5b # 6b"; }
function c(): string { return ".globl _fn_a\n.comm _x, 8\n.data"; }
echo a(), "|", b(), "|", c(), "\n";
"##;

const EXPECTED: &str = "3b 1f 2b 1b 964f|Ltmp1: _fn_x: _main_a@PAGE \"3b\" ; 4b // 5b # 6b|.globl _fn_a\n.comm _x, 8\n.data\n";

/// The sliced build and the whole assembly print the same bytes, the program's own.
#[test]
fn strings_that_read_like_assembly_survive_every_assembly_path() {
    for (name, jobs) in [("sliced", "4"), ("whole", "1")] {
        let dir = std::env::temp_dir().join(format!("elephc-asm-text-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("main.php"), PROGRAM).unwrap();
        let built = Command::new(env!("CARGO_BIN_EXE_elephc"))
            .args(["build", "main.php"])
            .current_dir(&dir)
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("ELEPHC_ASM_JOBS", jobs)
            .output()
            .expect("failed to spawn elephc");
        assert!(built.status.success(), "{name}: {}", String::from_utf8_lossy(&built.stderr));
        let run = Command::new(dir.join("main")).output().expect("failed to run the program");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(String::from_utf8_lossy(&run.stdout), EXPECTED, "{name}");
    }
}
