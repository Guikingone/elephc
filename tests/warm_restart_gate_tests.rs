//! Purpose:
//! Proves the checker's warm guard-seed restart answers exactly what the full restart answers,
//! over every example program and a set of exception-heavy fixtures.
//!
//! Called from:
//! - `cargo test --test integration warm_restart_gate_tests::` through Rust's test harness.
//!
//! Key details:
//! - Each program runs through `elephc build --check` with `ELEPHC_CHECK_GATE=1`, which makes the
//!   checker run the full restart next to the warm one and compare the complete `CheckResult`
//!   (and the diagnostics of a refused program). A difference panics in a debug build and prints
//!   `[elephc-check-gate]` in a release one; the tests fail on either.
//! - A program the compiler refuses for its own reasons (missing native package, deliberate error
//!   fixture) is still compared: both strategies must refuse it with the same diagnostics.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Resolves the elephc CLI binary path (cargo env var, fallback next to the test binary).
fn elephc_bin() -> String {
    std::env::var("CARGO_BIN_EXE_elephc").unwrap_or_else(|_| {
        let mut path = std::env::current_exe().expect("failed to resolve current test binary");
        path.pop();
        if path.ends_with("deps") {
            path.pop();
        }
        path.join("elephc").to_string_lossy().into_owned()
    })
}

/// Runs the gate over `main`, working in `dir`; returns the process' combined output and whether
/// the checker reported (or panicked on) a divergence.
fn gated_check(dir: &Path, main: &Path) -> (String, bool) {
    let output = Command::new(elephc_bin())
        .arg("build")
        .arg("--check")
        .arg(main)
        .current_dir(dir)
        .env("ELEPHC_CHECK_GATE", "1")
        .env("ELEPHC_RUNTIME_CACHE_DIR", crate::shared_runtime_cache_dir())
        .output()
        .expect("failed to spawn elephc");
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let diverged = log.contains("[elephc-check-gate]") || log.contains("restart strategy diverged");
    (log, diverged)
}

/// Programs where a guarded scalar argument sits in a callable body, so the guard seed grows and
/// the warm restart has bodies to walk again: functions, methods, closures, a function nobody
/// calls, property writes in a try, and a catch that depends on a callee's exception summary.
const FIXTURES: &[&str] = &[
    "<?php function f(int $x): int { return $x + 1; }\nfunction g($v) { try { return f($v); } catch (TypeError $e) { return -1; } }\necho g('5');\n",
    "<?php class K { public $p; public int $n = 0;\n function m($x) { try { $this->p = $this->inc($x); } catch (TypeError $e) { $this->p = null; } return $this->p; }\n function inc(int $v): int { $this->n++; return $v + 1; } }\n$k = new K(); echo $k->m('7');\n",
    "<?php function sink(string $s): string { return $s; }\n$c = function ($m) { try { return sink($m); } catch (Throwable $t) { return 'x'; } };\necho $c(5);\n",
    "<?php final class H { public bool $flag = false; public array $items = []; }\nfunction unreached(mixed $h) { if ($h instanceof H) { $h->flag = true; $h->items[] = 1; } }\nfunction guarded(int $i) { return $i; }\nfunction run($v) { try { return guarded($v); } finally { echo 'done'; } }\necho run(3);\n",
    "<?php interface I { function go(int $x): int; }\nclass A implements I { function go(int $x): int { return $x; } }\nclass B implements I { function go(int $x): int { throw new RuntimeException('b'); } }\nfunction use_it(I $i, $v) { try { return $i->go($v); } catch (RuntimeException | TypeError $e) { return 0; } }\necho use_it(new A, '1'), use_it(new B, 2);\n",
    "<?php function gen($v) { try { yield intdiv($v, 1); } catch (DivisionByZeroError $e) { yield 0; } }\nforeach (gen('4') as $x) { echo $x; }\n",
];

/// Every fixture agrees between the warm and the full restart.
#[test]
fn exception_heavy_fixtures_agree_between_warm_and_full_restart() {
    let dir = std::env::temp_dir().join(format!("elephc_warm_gate_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (index, source) in FIXTURES.iter().enumerate() {
        let main = dir.join(format!("fixture_{index}.php"));
        fs::write(&main, source).unwrap();
        let (log, diverged) = gated_check(&dir, &main);
        assert!(!diverged, "fixture {index} diverged:\n{log}");
        assert!(!log.contains("panicked"), "fixture {index} crashed the checker:\n{log}");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// Every `examples/*/main.php` agrees between the warm and the full restart, checked on a few
/// threads at a time.
#[test]
fn every_example_agrees_between_warm_and_full_restart() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut mains: Vec<PathBuf> = fs::read_dir(&root)
        .expect("examples directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path().join("main.php"))
        .filter(|path| path.is_file())
        .collect();
    mains.sort();
    assert!(mains.len() > 50, "the examples corpus went missing");
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failures = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some(main) = mains.get(index) else { break };
                let (log, diverged) = gated_check(main.parent().unwrap(), main);
                if diverged || log.contains("panicked") {
                    failures.lock().unwrap().push(format!("{}:\n{log}", main.display()));
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(failures.is_empty(), "{} example(s) diverged:\n{}", failures.len(), failures.join("\n---\n"));
}
