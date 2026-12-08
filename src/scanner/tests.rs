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
/// sources that carry the stubs — every column, messages included — so a prelude change
/// that adds or removes a thrown member fails here until the script regenerates the data.
/// The curl rows are re-derived from the prelude arms and the frozen surface, not copied
/// from the manifest.
#[test]
fn stub_manifest_matches_the_prelude_sources() {
    use std::collections::BTreeSet;
    type Row = (String, String, String, String);
    let image_source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/image_prelude.rs"));
    let curl_source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/curl_prelude.rs"));
    let surface_source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/scripts/docs/curl_surface.json"
    ));
    let manifest_source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/scanner/stubs.txt"));

    let mut derived: BTreeSet<Row> = BTreeSet::new();
    let mut cursor = 0;
    while let Some(start) = image_source[cursor..].find("e_str(\"") {
        let start = cursor + start + "e_str(\"".len();
        let Some(end) = image_source[start..].find('"') else {
            break;
        };
        let message = &image_source[start..start + end];
        cursor = start + end;
        if !message.contains("is not supported in elephc") {
            continue;
        }
        let head = message.split(" (").next().expect("non-empty message");
        let head = head.split(' ').next().expect("non-empty head");
        if message.trim_start().starts_with("is not supported") {
            continue; // dynamic message: not a static stub
        }
        if let Some((class, method)) = head.split_once("::") {
            let method = method
                .strip_suffix("()")
                .unwrap_or_else(|| panic!("unparsed image stub phrase: {message:?}"));
            derived.insert((
                "method".to_string(),
                "image".to_string(),
                format!("{class}::{method}"),
                message.to_string(),
            ));
        } else if head.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !head.is_empty() {
            derived.insert((
                "class".to_string(),
                "image".to_string(),
                head.to_string(),
                message.to_string(),
            ));
        } else {
            panic!("unparsed image stub phrase: {message:?}");
        }
    }

    // Curl: every `$option === N` arm guarded by the unsupported-warning call, with N
    // resolved to its constant name through the frozen surface table.
    let surface: serde_json::Value =
        serde_json::from_str(surface_source).expect("curl surface JSON parses");
    let constants = surface["constants"]
        .as_object()
        .expect("curl surface carries constants");
    let lines: Vec<&str> = curl_source.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        if !line.contains("__elephc_curl_multi_setopt_unsupported_warning($option);") {
            continue;
        }
        // The bridge also reports `$applied === 0` generically (an option libcurl itself
        // refused): that site names no specific constant and is not a manifest row, so
        // only the explicitly guarded arms derive entries.
        let Some(guard) = lines[..index]
            .iter()
            .rev()
            .take(3)
            .find_map(|candidate| candidate.split("$option === ").nth(1))
        else {
            continue;
        };
        let number: i64 = guard
            .trim()
            .trim_end_matches(')')
            .trim_end_matches(" {")
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("unparsed curl option guard: {guard:?}"));
        let name = constants
            .iter()
            .find(|(_, value)| value.as_i64() == Some(number))
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| panic!("curl option {number} has no surface name"));
        derived.insert((
            "const".to_string(),
            "curl".to_string(),
            name.clone(),
            format!(
                "{name} is not supported by this build (curl_multi_setopt() answers false with an unsupported-option warning)"
            ),
        ));
    }

    let committed: BTreeSet<Row> = manifest_source
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let parts: Vec<&str> = line.split('\t').collect();
            let [kind, surface, identifier, message] = parts.as_slice() else {
                panic!("malformed manifest row {line:?}");
            };
            (
                kind.to_string(),
                surface.to_string(),
                identifier.to_string(),
                message.to_string(),
            )
        })
        .collect();
    assert_eq!(derived, committed, "the stub manifest drifted from the sources");
}

/// A user class method sharing a stub's name must not be attributed to the builtin when
/// the manifest class is never referenced (the class-qualified gate).
#[test]
fn stub_methods_require_their_manifest_class() {
    let program = parse(
        "<?php class Mine { public function distortImage(int $a, array $b, bool $c): bool { return true; } }\n$m = new Mine(); $m->distortImage(1, [], false);",
    );
    let findings = stub_findings(&program);
    assert!(
        !findings.iter().any(|line| line.contains("Imagick::distortImage")),
        "a user method must not be reported as the builtin: {findings:?}"
    );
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
        strict_php: false,
        fail_on: FailOn::Blocking,
        findings: vec![Finding {
            tier: Tier::Package,
            site: Some(Span::new(7, 2)),
            symbol: "iconv_mime_encode()".to_string(),
            message: "iconv_mime_encode() requires the managed package(s): iconv".to_string(),
            remediation: Remediation::Package {
                packages: vec!["iconv"],
                flag: Some("iconv"),
            },
            vendor_only: false,
        }],
    };
    let text = report::render_text(&outcome, false, FailOn::Blocking);
    assert!(text.starts_with("Scan app.php\n"), "{text:?}");
    assert!(text.contains("packages \u{00b7} 1"), "{text:?}");
    assert!(text.contains("package[app.php:7:2]: iconv_mime_encode() requires the managed package(s): iconv"), "{text:?}");
    assert!(text.contains("Result: 1 package · 0 blockers · 0 unscannable · 0 stubs"), "{text:?}");
    assert!(text.contains("Compiles as: elephc build app.php\n"), "{text:?}");
    assert!(text.contains("Declare first: elephc native add iconv"), "{text:?}");
    assert!(!text.contains("--with-iconv"), "a package finding must not put a flag on the build line: {text:?}");
    assert!(!text.contains("\nblockers \u{00b7}"), "an empty tier must not render a section: {text:?}");
}

/// A one-file closure prints `1 file`, not `1 files`, in the report header.
#[test]
fn renderer_uses_the_singular_for_one_file() {
    let outcome = Outcome {
        entry: "app.php".to_string(),
        files_scanned: 1,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        strict_php: false,
        fail_on: FailOn::Blocking,
        findings: vec![],
    };
    let text = report::render_text(&outcome, false, FailOn::Blocking);
    assert!(text.contains("1 file in the include closure"), "{text:?}");
    assert!(!text.contains("1 files"), "{text:?}");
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
        strict_php: false,
        fail_on: FailOn::Blocking,
        findings: vec![Finding {
            tier: Tier::Blocking,
            site: None,
            symbol: "PHP profile".to_string(),
            message: "blocked".to_string(),
            remediation: Remediation::Flag {
                flag: "--php-version <PROFILE>".to_string(),
            },
            vendor_only: false,
        }],
    };
    assert_eq!(report::exit_code(&blocker, FailOn::Blocking), 2);
    let advisory_only = Outcome {
        strict_php: false,
        fail_on: FailOn::Blocking,
        findings: vec![Finding {
            tier: Tier::Package,
            site: None,
            symbol: "iconv_mime_encode()".to_string(),
            message: "needs".to_string(),
            remediation: Remediation::Package {
                packages: vec!["iconv"],
                flag: Some("iconv"),
            },
            vendor_only: false,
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
