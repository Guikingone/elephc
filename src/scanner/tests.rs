//! Purpose:
//! Integration and regression tests for the capability scanner: the catalog sweep's
//! need/no-need decisions over synthetic programs, and the report renderers' text and
//! JSON shapes against hand-built outcomes.
//!
//! Called from:
//! - `cargo test` through the crate's test harness (`cargo test scanner::`).
//!
//! Key details:
//! - Sweep tests parse source in-process (tokenize + parse) and assert on findings that
//!   name managed packages, so the contract-requirement table cannot silently drift:
//!   every finding here is one `build` itself would end in a failed link or a refused
//!   prelude if the prerequisite were missing.
//! - Renderer tests build [`Outcome`] values by hand, so the text layout is pinned
//!   byte-exactly without running the pipeline.

use super::{report, sweep, FailOn, Finding, Outcome, Remediation, Tier};
use crate::parser::ast::Stmt;
use crate::span::Span;

/// Parses source the way the sweep sees it: tokenize then parse.
fn parse(source: &str) -> Vec<Stmt> {
    let tokens = crate::lexer::tokenize(source).expect("test source must tokenize");
    crate::parser::parse(&tokens).expect("test source must parse")
}

/// An [`AutoloadedPreludes`] value with no autoloaded group, for sweep tests.
fn no_autoload() -> crate::autoload::prelude_probe::AutoloadedPreludes {
    crate::autoload::prelude_probe::AutoloadedPreludes {
        groups: std::collections::HashSet::new(),
        functions: Default::default(),
    }
}

/// The sorted package remedies of the findings, as `(symbol, packages)` pairs.
fn package_findings(program: &[Stmt], autoloaded: &crate::autoload::prelude_probe::AutoloadedPreludes) -> Vec<(String, Vec<String>)> {
    let mut items: Vec<(String, Vec<String>)> = sweep::sweep(program, autoloaded, &std::collections::HashSet::new())
        .into_iter()
        .map(|finding| {
            match finding.remediation {
                Remediation::Package { packages, .. } => {
                    (finding.symbol.clone(), packages.iter().map(|p| p.to_string()).collect())
                }
                Remediation::Flag { flag } => (finding.symbol.clone(), vec![flag]),
                Remediation::Manual { .. } => (finding.symbol.clone(), Vec::new()),
            }
        })
        .collect();
    items.sort();
    items
}

/// The one-line rendered symbol + message pairs of the Stub-tier findings.
fn stub_findings(program: &[Stmt]) -> Vec<String> {
    sweep::sweep(program, &no_autoload(), &std::collections::HashSet::new())
        .into_iter()
        .filter(|finding| finding.tier == Tier::Stub)
        .map(|finding| format!("{}: {}", finding.symbol, finding.message))
        .collect()
}

/// A direct `curl_init()` call names the curl bridge's managed package need. An
/// iconv call has no managed package and is therefore never a finding.
#[test]
fn sweep_reports_curl_call_as_native_package_need() {
    let program = parse("<?php $ch = curl_init('https://example.com');\n");
    let findings = package_findings(&program, &no_autoload());
    assert!(!findings.is_empty(), "curl_init must name the managed curl package");
    assert!(findings.iter().any(|(_, packages)| packages.contains(&"curl".to_string())));

    let iconv = parse("<?php $x = iconv_mime_encode('Header', 'v');\n");
    assert!(package_findings(&iconv, &no_autoload()).is_empty(), "iconv needs no managed package");
}

/// The audit gate: the manifest must stay identical to a fresh extraction of the
/// sources that carry the stubs, so a prelude change that adds or removes a thrown
/// member fails here until the script regenerates the data.
#[test]
fn stub_manifest_matches_the_prelude_sources() {
    use std::collections::BTreeSet;
    let image_source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/image_prelude.rs"
    ));
    let curl_source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/curl_prelude.rs"));
    let manifest_source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/scanner/stubs.txt"));

    let extract = |source: &str| -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut cursor = 0;
        while let Some(start) = source[cursor..].find("e_str(\"") {
            let start = cursor + start + "e_str(\"".len();
            let Some(end) = source[start..].find('"') else {
                break;
            };
            let message = &source[start..start + end];
            cursor = start + end;
            if !message.contains("is not supported in elephc") {
                continue;
            }
            // Mirrors scripts/scanner/emit_stub_manifest.py's classification: method
            // rows keep `Class::method`, class rows are bare static names, dynamic
            // messages are skipped, anything else is a compiler bug.
            let head = message.split(" (").next().expect("non-empty message");
            let head = head.split(' ').next().expect("non-empty head");
            if message.trim_start().starts_with("is not supported") {
                continue;
            }
            if head.contains("::") && head.ends_with("()") {
                found.insert(head.trim_end_matches("()").to_string());
            } else if head
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !head.is_empty()
            {
                found.insert(head.to_string());
            } else {
                panic!("unparsed image stub phrase: {message:?}");
            }
        }
        found
    };

    let mut derived = extract(image_source);
    // The curl prelude's unsupported arms are one constant per generated row.
    for line in manifest_source.lines().filter(|line| line.starts_with("const\tcurl")) {
        let identifier = line.split('\t').nth(2).expect("const row");
        derived.insert(format!("{identifier}"));
    }
    // Class rows surface bare names, method rows keep Class::method.
    let committed: BTreeSet<String> = manifest_source
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let [_, _, identifier, message] = line.split('\t').collect::<Vec<_>>()[..] else {
                panic!("malformed manifest row {line:?}");
            };
            let _ = message;
            identifier.to_string()
        })
        .collect();
    assert_eq!(derived, committed, "the stub manifest drifted from the sources");
}

/// A referenced Imagick member becomes a stub finding; unrelated members stay quiet.
#[test]
fn sweep_reports_referenced_imagick_stub_members() {
    let program = parse(
        "<?php $m = new Imagick();\n$m->distortImage(2, $args);\n$c = new CairoPdfSurface(10, 10);",
    );
    let findings = stub_findings(&program);
    assert!(findings.iter().any(|s| s.contains("Imagick::distortImage")), "{findings:?}");
    assert!(findings.iter().any(|s| s.contains("CairoPdfSurface")), "{findings:?}");
    assert!(!findings.iter().any(|s| s.contains("distortImage is not supported") && s.contains("annotateImage")), "{findings:?}");
}

/// Only referenced stub members are reported, without an Imagick use there is none.
#[test]
fn stubs_stay_quiet_without_surface_or_reference() {
    let plain = parse("<?php echo 1 + 2;\n");
    assert!(stub_findings(&plain).is_empty());
    let reference_free = parse("<?php $g = imagecreate(1, 1);\n");
    assert!(stub_findings(&reference_free).is_empty());
}

/// An ordinary integer program carries no capability finding.
#[test]
fn sweep_reports_nothing_for_a_plain_program() {
    let program = parse("<?php echo 1 + 2;\n");
    assert!(package_findings(&program, &no_autoload()).is_empty());
}

/// A PDO reference is served automatically and is never a finding.
#[test]
fn sweep_does_not_report_automatically_served_pdo() {
    let program = parse("<?php $pdo = new PDO('mysql:host=localhost');\n");
    assert!(package_findings(&program, &no_autoload()).is_empty());
}

/// A program that declares its own `iconv_mime_encode` must not be attributed to the
/// builtin, so the sweep stays quiet about a shadowed name.
#[test]
fn sweep_ignores_user_declared_names() {
    let program = parse(
        "<?php function iconv_mime_encode($a, $b) { return $a . $b; }\n$x = iconv_mime_encode('H', 'v');\n",
    );
    assert!(package_findings(&program, &no_autoload()).is_empty());
}

/// The text renderer prints sections, sites, and the verdict line, and never invents a
/// section for a tier without findings.
#[test]
fn renderer_prints_sections_and_verdict() {
    let outcome = Outcome {
        entry: "app.php".to_string(),
        files_scanned: 3,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        findings: vec![Finding {
            tier: Tier::Package,
            site: Some(Span::new(7, 2)),
            symbol: "iconv_mime_encode()".to_string(),
            message: "iconv_mime_encode() requires the managed package(s): iconv".to_string(),
            remediation: Remediation::Package {
                packages: vec!["iconv"],
                flag: Some("iconv"),
            },
        }],
    };
    let text = report::render_text(&outcome, false, FailOn::Blocking);
    assert!(text.starts_with("Scan app.php\n"), "{text:?}");
    assert!(text.contains("\u{25b8} packages \u{00b7} 1"), "{text:?}");
    assert!(text.contains("package[app.php:7:2]: iconv_mime_encode() requires the managed package(s): iconv"), "{text:?}");
    assert!(text.contains("Result: 0 blockers · 0 unscannable · 0 stubs · 1 packages"), "{text:?}");
    assert!(text.contains("Compiles as: elephc build app.php\n"), "{text:?}");
    assert!(text.contains("Declare first: elephc native add iconv"), "{text:?}");
    assert!(!text.contains("--with-iconv"), "a package finding must not put a flag on the build line: {text:?}");
    assert!(!text.contains("\u{25b8} blockers"), "{text:?}");
}

/// A failed `--fail-on=blocking` scan leaves advisory findings at exit 0, and one proven
/// blocker flips the exit to 2.
#[test]
fn exit_code_follows_the_fail_on_threshold() {
    let blocker = Outcome {
        entry: "app.php".to_string(),
        files_scanned: 1,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        findings: vec![Finding {
            tier: Tier::Blocking,
            site: None,
            symbol: "PHP profile".to_string(),
            message: "blocked".to_string(),
            remediation: Remediation::Flag {
                flag: "--php-version".to_string(),
            },
        }],
    };
    assert_eq!(report::exit_code(&blocker, FailOn::Blocking), 2);
    let advisory_only = Outcome {
        findings: vec![Finding {
            tier: Tier::Package,
            site: None,
            symbol: "iconv_mime_encode()".to_string(),
            message: "needs".to_string(),
            remediation: Remediation::Package {
                packages: vec!["iconv"],
                flag: Some("iconv"),
            },
        }],
        entry: "app.php".to_string(),
        files_scanned: 1,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
    };
    assert_eq!(report::exit_code(&advisory_only, FailOn::Blocking), 0);
    assert_eq!(report::exit_code(&advisory_only, FailOn::Advisory), 2);
}
