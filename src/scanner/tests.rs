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

use super::{filter_declared_packages, report, sweep, FailOn, Finding, Outcome, Remediation, Tier};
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
    let mut items: Vec<(String, Vec<String>)> = sweep::sweep(program, autoloaded)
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
    sweep::sweep(program, &no_autoload())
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

/// The sweep covers the zip, pgsql and sodium surfaces the autoload probe knows about.
#[test]
fn sweep_reports_zip_pgsql_and_sodium_packages() {
    let zip = parse("<?php $z = new ZipArchive();\n");
    let zip_findings = package_findings(&zip, &no_autoload());
    assert!(
        zip_findings.iter().any(|(_, packages)| packages.contains(&"libzip".to_string())),
        "ZipArchive must name the managed libzip package: {zip_findings:?}"
    );

    let pgsql = parse("<?php pg_connect('host=localhost');\n");
    let pgsql_findings = package_findings(&pgsql, &no_autoload());
    assert!(
        pgsql_findings.iter().any(|(_, packages)| packages.contains(&"libpq".to_string())),
        "pg_connect must name the managed libpq package: {pgsql_findings:?}"
    );

    let sodium = parse("<?php sodium_crypto_secretbox('m', 'n', 'k');\n");
    let sodium_findings = package_findings(&sodium, &no_autoload());
    assert!(
        sodium_findings.iter().any(|(_, packages)| packages.contains(&"libsodium".to_string())),
        "sodium_* must name the managed libsodium package: {sodium_findings:?}"
    );
}

/// A vendor-only regex use still needs the managed PCRE2 package, even though `regex`
/// is a runtime capability rather than a bridge.
#[test]
fn sweep_reports_vendor_only_pcre2() {
    let autoloaded = crate::autoload::prelude_probe::AutoloadedPreludes {
        groups: ["pcre"].into_iter().collect(),
        functions: Default::default(),
    };
    let program = parse("<?php echo 1;\n");
    let findings = package_findings(&program, &autoloaded);
    assert!(
        findings.iter().any(|(_, packages)| packages.contains(&"pcre2".to_string())),
        "vendor pcre must name pcre2: {findings:?}"
    );
}

/// Curl has no contract requirement bucket, so its site comes from the surface prefix:
/// the report must attribute the earliest curl_* call, not leave the finding site-less.
#[test]
fn sweep_attributes_the_earliest_curl_reference() {
    let program = parse("<?php\ncurl_exec($h);\ncurl_close($h);\n");
    let findings = sweep::sweep(&program, &no_autoload());
    let curl = findings
        .iter()
        .find(|finding| finding.remediation.flag() == Some("curl"))
        .expect("curl is required");
    let site = curl.site.expect("curl must carry a call-site span");
    assert_eq!(site.line, 2, "{curl:?}");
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

    // Curl: the current prelude only has the generic `$applied === 0` branch, so this
    // extraction derives no rows today. N is resolved through the frozen surface table
    // when a per-option arm returns; the empty set is still pinned against the manifest.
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

/// A builtin method stub is reported when the class and method are correlated on a
/// receiver; two independent names elsewhere are not enough.
#[test]
fn stub_methods_require_a_correlated_receiver_class() {
    let positive = parse(
        "<?php $img = new Imagick(); $img->distortImage(1, [], false);\n",
    );
    let findings = stub_findings(&positive);
    assert!(
        findings.iter().any(|line| line.contains("Imagick::distortImage")),
        "a real Imagick receiver must be reported: {findings:?}"
    );

    let false_positive = parse(
        "<?php $draw = new ImagickDraw(); $view = new stdClass(); $view->render();\n",
    );
    let findings = stub_findings(&false_positive);
    assert!(
        !findings.iter().any(|line| line.contains("ImagickDraw::render")),
        "ImagickDraw and render occur independently and must not be paired: {findings:?}"
    );
}

/// Receiver bindings are callable-local: a `new Imagick` in one function must not
/// attribute a method call in another function.
#[test]
fn stub_does_not_leak_receivers_between_functions() {
    let program = parse(
        "<?php function make_image() { $img = new Imagick(); return $img; } function transform($img) { $img->distortImage(1, [], false); }\n",
    );
    let findings = stub_findings(&program);
    assert!(
        !findings.iter().any(|line| line.contains("Imagick::distortImage")),
        "receiver bindings must not cross a function boundary: {findings:?}"
    );
}

/// A user class declared in a namespace is distinct from the global builtin stub class,
/// even when both spell the same short name.
#[test]
fn stub_does_not_match_namespaced_user_class() {
    let program = parse(
        "<?php namespace Foo; class Imagick { function distortImage($a, $b, $c) { return 1; } } $i = new Imagick(); $i->distortImage(1, [], false);\n",
    );
    let findings = stub_findings(&program);
    assert!(
        !findings.iter().any(|line| line.contains("Imagick::distortImage")),
        "a namespaced user class must not match the global builtin stub: {findings:?}"
    );
}

/// A receiver assignment inside one conditional branch must not leak into a sibling branch.
#[test]
fn stub_does_not_leak_receivers_across_branches() {
    let program = parse(
        "<?php class Mine {} $i = new Mine(); if ($flag) { $i = new Imagick(); } else { $i->distortImage(1, [], false); }\n",
    );
    let findings = stub_findings(&program);
    assert!(
        !findings.iter().any(|line| line.contains("Imagick::distortImage")),
        "an assignment in the then branch must not attribute the else branch: {findings:?}"
    );
}

/// Loop writes replace a receiver binding: a `foreach` value variable must not keep a
/// stale `new Imagick` binding for the body.
#[test]
fn stub_does_not_keep_stale_receivers_across_loop_writes() {
    let program = parse(
        "<?php class Mine { function distortImage($a, $b, $c) { return 1; } } $i = new Imagick(); foreach ([new Mine()] as $i) { $i->distortImage(1, [], false); }\n",
    );
    let findings = stub_findings(&program);
    assert!(
        !findings.iter().any(|line| line.contains("Imagick::distortImage")),
        "a foreach value variable replaces the stale binding: {findings:?}"
    );
}

/// Conditional expression branches only contribute receiver bindings every branch agrees
/// on; an assignment in the then arm must not attribute a call after the expression.
#[test]
fn stub_does_not_leak_receivers_from_conditional_expressions() {
    let ternary = parse(
        "<?php class Mine {} $i = new Mine(); $flag ? ($i = new Imagick()) : null; $i->distortImage(1, [], false);\n",
    );
    let findings = stub_findings(&ternary);
    assert!(
        !findings.iter().any(|line| line.contains("Imagick::distortImage")),
        "a ternary arm must not attribute the continuation: {findings:?}"
    );

    let short_circuit = parse(
        "<?php class Mine {} $i = new Mine(); $flag && ($i = new Imagick()); $i->distortImage(1, [], false);\n",
    );
    let findings = stub_findings(&short_circuit);
    assert!(
        !findings.iter().any(|line| line.contains("Imagick::distortImage")),
        "a short-circuited assignment must not attribute the continuation: {findings:?}"
    );

    let match_expr = parse(
        "<?php class Mine {} $i = new Mine(); match ($flag) { true => ($i = new Imagick()), false => null }; $i->distortImage(1, [], false);\n",
    );
    let findings = stub_findings(&match_expr);
    assert!(
        !findings.iter().any(|line| line.contains("Imagick::distortImage")),
        "a match arm must not attribute the continuation: {findings:?}"
    );
}

/// A `try`/`catch` pair is a branch: a catch assignment must not attribute the path where
/// the try body completed normally.
#[test]
fn stub_does_not_leak_receivers_from_catch_branches() {
    let program = parse(
        "<?php class Mine {} $i = new Mine(); try { $ok = true; } catch (Throwable $e) { $i = new Imagick(); } $i->distortImage(1, [], false);\n",
    );
    let findings = stub_findings(&program);
    assert!(
        !findings.iter().any(|line| line.contains("Imagick::distortImage")),
        "a catch assignment must not attribute the non-throwing path: {findings:?}"
    );
}

/// Loop and switch writes are branch-local: one iteration/case assigning a prelude
/// receiver must not attribute a call after the construct.
#[test]
fn stub_does_not_leak_receivers_from_loops_and_switch() {
    let cases = [
        "<?php class Mine {} $i = new Mine(); while ($flag) { $i = new Imagick(); break; } $i->distortImage(1, [], false);\n",
        "<?php class Mine {} $i = new Mine(); for (; $flag; ) { $i = new Imagick(); break; } $i->distortImage(1, [], false);\n",
        "<?php class Mine {} $i = new Mine(); do { if (!$flag) { break; } $i = new Imagick(); } while (false); $i->distortImage(1, [], false);\n",
        "<?php class Mine {} $i = new Mine(); switch ($flag) { case true: break; default: $i = new Imagick(); break; } $i->distortImage(1, [], false);\n",
        "<?php class Mine {} $i = new Mine(); $x = $maybe ?? ($i = new Imagick()); $i->distortImage(1, [], false);\n",
        "<?php class Mine {} $i = new Mine(); $x = $maybe ?: ($i = new Imagick()); $i->distortImage(1, [], false);\n",
    ];
    for source in cases {
        let findings = stub_findings(&parse(source));
        assert!(
            !findings.iter().any(|line| line.contains("Imagick::distortImage")),
            "a conditional assignment must not attribute the continuation: {source} -> {findings:?}"
        );
    }
}

/// `method_exists` names a member but does not call it; it must not create a stub finding.
#[test]
fn stub_does_not_treat_method_exists_as_a_call() {
    let program = parse(
        "<?php $img = new Imagick(); if (method_exists('Imagick', 'distortImage')) { echo 'has'; }\n",
    );
    let findings = stub_findings(&program);
    assert!(
        !findings.iter().any(|line| line.contains("Imagick::distortImage")),
        "an introspection probe is not a call: {findings:?}"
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
        files_total: 3,
        files_autoloaded: 0,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        strict_php: false,
        fail_on: FailOn::Blocking,
        build_options: vec![],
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
    assert!(text.contains("Build with: elephc build app.php\n"), "{text:?}");
    assert!(text.contains("code generation was not checked"), "{text:?}");
    assert!(text.contains("Declare first: elephc native add iconv --target macos-aarch64"), "{text:?}");
    assert!(!text.contains("--with-iconv"), "a package finding must not put a flag on the build line: {text:?}");
    assert!(!text.contains("\nblockers \u{00b7}"), "an empty tier must not render a section: {text:?}");
}

/// A one-file closure prints `1 file`, not `1 files`, in the report header.
#[test]
fn renderer_uses_the_singular_for_one_file() {
    let outcome = Outcome {
        entry: "app.php".to_string(),
        files_total: 1,
        files_autoloaded: 0,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        strict_php: false,
        fail_on: FailOn::Blocking,
        build_options: vec![],
        findings: vec![],
    };
    let text = report::render_text(&outcome, false, FailOn::Blocking);
    assert!(text.contains("1 file in the file closure"), "{text:?}");
    assert!(!text.contains("1 files"), "{text:?}");
}

/// Packages the manifest already declares disappear from the report; a declared but stale
/// lock becomes the install command instead of another `native add`.
#[test]
fn declared_packages_are_not_demanded_again() {
    /// Builds a package-tier finding carrying only the package list under test.
    fn package(packages: Vec<&'static str>) -> Finding {
        Finding {
            tier: Tier::Package,
            site: None,
            symbol: "surface".to_string(),
            message: "surface requires the managed package(s)".to_string(),
            remediation: Remediation::Package {
                packages,
                flag: None,
            },
            vendor_only: false,
        }
    }

    let fresh = crate::native_deps::DeclaredPackages {
        packages: ["libzip"].into_iter().map(str::to_string).collect(),
        ready: ["libzip"].into_iter().map(str::to_string).collect(),
        lock_fresh: true,
    };
    let mut findings = vec![package(vec!["libzip"]), package(vec!["libpq"])];
    filter_declared_packages(&mut findings, &fresh, "macos-aarch64", "app.php");
    assert_eq!(findings.len(), 1);
    assert!(matches!(
        &findings[0].remediation,
        Remediation::Package { packages, .. } if packages == &["libpq"]
    ));
    assert!(!findings.iter().any(|finding| finding.symbol == "native lock"));

    let stale = crate::native_deps::DeclaredPackages {
        packages: ["libzip"].into_iter().map(str::to_string).collect(),
        ready: Default::default(),
        lock_fresh: false,
    };
    let mut findings = vec![package(vec!["libzip"])];
    filter_declared_packages(&mut findings, &stale, "linux-x86_64", "app.php");
    assert!(matches!(
        &findings[0].remediation,
        Remediation::Manual { hint } if hint.contains("elephc native install --target linux-x86_64")
    ));
    assert!(
        findings[0]
            .message
            .contains("elephc native install --target linux-x86_64"),
        "the command must survive a piped report: {}",
        findings[0].message
    );

    // A stale lock blocks the build even when the needed package is not declared yet:
    // keep the `native add` row and add the install command.
    let mut findings = vec![package(vec!["libpq"])];
    filter_declared_packages(&mut findings, &stale, "linux-x86_64", "app.php");
    assert_eq!(findings.len(), 2);
    assert!(findings.iter().any(|finding| matches!(
        &finding.remediation,
        Remediation::Package { packages, .. } if packages == &["libpq"]
    )));
    assert!(findings.iter().any(|finding| finding.symbol == "native lock"));

    // An empty manifest cannot be stale for the needed package: the missing declaration
    // is the only remediation, so no misleading native-lock row is added.
    let empty_stale = crate::native_deps::DeclaredPackages {
        packages: Default::default(),
        ready: Default::default(),
        lock_fresh: false,
    };
    let mut findings = vec![package(vec!["libmagic"])];
    filter_declared_packages(&mut findings, &empty_stale, "linux-x86_64", "app.php");
    assert_eq!(findings.len(), 1);
    assert!(!findings.iter().any(|finding| finding.symbol == "native lock"));

    // A fresh lock is not enough: a declared package whose target artifact is absent
    // must keep an install finding instead of disappearing from a clean scan.
    let missing = crate::native_deps::DeclaredPackages {
        packages: ["libzip"].into_iter().map(str::to_string).collect(),
        ready: Default::default(),
        lock_fresh: true,
    };
    let mut findings = vec![package(vec!["libzip"])];
    filter_declared_packages(&mut findings, &missing, "linux-x86_64", "app.php");
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].symbol, "native artifact");
    assert!(findings[0]
        .message
        .contains("elephc native install --locked --target linux-x86_64"));
}

/// One physical file in both the include and autoload lists is counted once, both in
/// the closure total and in the autoloaded subset.
#[test]
fn closure_counts_each_physical_file_once() {
    let dir = std::env::temp_dir().join(format!("elephc-scan-closure-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let entry = dir.join("main.php");
    let shared = dir.join("vendor.php");
    let other = dir.join("other.php");
    for path in [&entry, &shared, &other] {
        std::fs::write(path, "<?php\n").unwrap();
    }
    let hardlink = dir.join("vendor-hardlink.php");
    std::fs::hard_link(&shared, &hardlink).unwrap();
    let included = vec![shared.clone(), hardlink.clone(), other.clone()];
    let autoloaded = vec![shared.clone(), hardlink.clone()];
    assert_eq!(
        super::closure_len(entry.to_str().unwrap(), &included, &autoloaded),
        3
    );
    assert_eq!(super::autoloaded_len(&autoloaded), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Template substitution is single-pass: an entry path containing `__SCAN_DATA__` is a
/// title, not a second copy of the payload.
#[test]
fn html_renderer_does_not_rescan_substituted_values() {
    let outcome = Outcome {
        entry: "__SCAN_DATA__.php".to_string(),
        files_total: 1,
        files_autoloaded: 0,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        strict_php: false,
        fail_on: FailOn::Blocking,
        build_options: vec![],
        findings: vec![],
    };
    let path = std::env::temp_dir().join(format!(
        "elephc-scan-html-placeholder-{}.html",
        std::process::id()
    ));
    super::html::write_html(&outcome, path.to_str().expect("utf-8 temp path"))
        .expect("write html");
    let page = std::fs::read_to_string(&path).expect("read html");
    assert!(
        page.contains("<title>Scan __SCAN_DATA__.php"),
        "the title must keep its literal placeholder: {}",
        &page[..page.len().min(300)]
    );
    let marker = "const DATA = ";
    let start = page.find(marker).expect("data marker") + marker.len();
    let end = page[start..].find(";\n").expect("data terminator");
    let data: serde_json::Value =
        serde_json::from_str(&page[start..start + end]).expect("payload parses");
    assert_eq!(data["entry"], "__SCAN_DATA__.php");
    assert!(page.contains("id=\"c-unscannable\""), "the verdict bar needs an unscannable count");
    assert!(page.contains("DATA.summary.unscannable"), "the count must read the payload");
    assert!(page.contains("quoteArg(DATA.entry)"), "the visible command needs the full entry");
    assert!(
        page.contains("const byFile = Object.create(null)"),
        "sidebar file map must not collide with inherited Object keys"
    );
    let _ = std::fs::remove_file(path);
}

/// The header and JSON count the file closure once: withheld files are not scanned,
/// and Composer-autoloaded files are reported separately.
#[test]
fn renderer_counts_healthy_withheld_and_autoloaded_files() {
    let outcome = Outcome {
        entry: "app.php".to_string(),
        files_total: 4,
        files_autoloaded: 1,
        files_withheld: 1,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        strict_php: false,
        fail_on: FailOn::Blocking,
        build_options: vec![],
        findings: vec![],
    };
    let text = report::render_text(&outcome, false, FailOn::Blocking);
    assert!(
        text.contains("4 files in the file closure \u{00b7} 3 scanned \u{00b7} 1 withheld"),
        "{text:?}"
    );
    assert!(
        text.contains("1 composer-autoloaded file analyzed"),
        "{text:?}"
    );
    let json = report::report_json(&outcome);
    assert_eq!(json["files"]["total"], 4);
    assert_eq!(json["files"]["scanned"], 3);
    assert_eq!(json["files"]["unscannable"], 1);
    assert_eq!(json["files"]["autoloaded"], 1);
    assert_eq!(json["summary"]["unscannable"], 0);
}

/// `files.unscannable` counts withheld files, while `summary.unscannable` counts the
/// findings they produce: one broken include can raise several name errors.
#[test]
fn renderer_counts_unscannable_findings_separately_from_withheld_files() {
    let finding = |symbol: &str, message: &str| Finding {
        tier: Tier::Unscannable,
        site: None,
        symbol: symbol.to_string(),
        message: message.to_string(),
        remediation: Remediation::Manual {
            hint: "fix the broken include first".to_string(),
        },
        vendor_only: false,
    };
    let outcome = Outcome {
        entry: "app.php".to_string(),
        files_total: 2,
        files_autoloaded: 0,
        files_withheld: 1,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        strict_php: false,
        fail_on: FailOn::Blocking,
        build_options: vec![],
        findings: vec![
            finding("broken.php", "failed to parse: Expected parameter variable"),
            finding("a.php", "Undefined class: A"),
        ],
    };
    let json = report::report_json(&outcome);
    assert_eq!(json["files"]["unscannable"], 1);
    assert_eq!(json["summary"]["unscannable"], 2);
}

/// The compile command is a claim: while blockers or unscannable files exist, the report
/// says the build happens after the fixes instead of claiming it compiles.
#[test]
fn renderer_does_not_claim_a_build_while_blocked() {
    let outcome = Outcome {
        entry: "app.php".to_string(),
        files_total: 1,
        files_autoloaded: 0,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        strict_php: false,
        fail_on: FailOn::Blocking,
        build_options: vec![],
        findings: vec![Finding {
            tier: Tier::Blocking,
            site: None,
            symbol: "PHP profile".to_string(),
            message: "this program needs PHP 8.4".to_string(),
            remediation: Remediation::Flag {
                flag: "--php-version 8.4".to_string(),
            },
            vendor_only: false,
        }],
    };
    let text = report::render_text(&outcome, false, FailOn::Blocking);
    assert!(
        text.contains("Build after fixes: elephc build app.php --php-version 8.4"),
        "{text:?}"
    );
    assert!(!text.contains("Compiles as:"), "{text:?}");
}

/// `elephc native add` takes one package, so a multi-package need becomes a shell sequence
/// and the help names each command separately.
#[test]
fn renderer_emits_one_native_add_per_package() {
    let outcome = Outcome {
        entry: "app.php".to_string(),
        files_total: 1,
        files_autoloaded: 0,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        strict_php: false,
        fail_on: FailOn::Blocking,
        build_options: vec![],
        findings: vec![Finding {
            tier: Tier::Package,
            site: None,
            symbol: "fileinfo".to_string(),
            message: "the build requires the managed package(s): libmagic, pcre2".to_string(),
            remediation: Remediation::Package {
                packages: vec!["libmagic", "pcre2"],
                flag: None,
            },
            vendor_only: false,
        }],
    };
    let text = report::render_text(&outcome, true, FailOn::Blocking);
    assert!(
        text.contains("Declare first: elephc native add libmagic --target macos-aarch64 && elephc native add pcre2 --target macos-aarch64"),
        "{text:?}"
    );
    assert!(
        text.contains("help: declare them with 'elephc native add libmagic --target macos-aarch64' and 'elephc native add pcre2 --target macos-aarch64'"),
        "{text:?}"
    );
    assert!(!text.contains("elephc native add libmagic pcre2"), "{text:?}");
}

/// The suggested build repeats the scan's result-affecting options and quotes paths
/// that need it, instead of describing a different build.
#[test]
fn renderer_repeats_scan_options_and_quotes_paths() {
    let outcome = Outcome {
        entry: "main app.php".to_string(),
        files_total: 1,
        files_autoloaded: 0,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        strict_php: true,
        fail_on: FailOn::Blocking,
        build_options: vec![
            "--strict-php".to_string(),
            "--define FOO".to_string(),
            "--ini 'a b=c'".to_string(),
        ],
        findings: vec![],
    };
    let text = report::render_text(&outcome, false, FailOn::Blocking);
    assert!(
        text.contains(
            "Build with: elephc build 'main app.php' --strict-php --define FOO --ini 'a b=c'"
        ),
        "{text:?}"
    );
    assert!(text.contains("code generation was not checked"), "{text:?}");
}

/// The build command must survive a paste: quote spaces, quotes and shell
/// metacharacters, and leave safe arguments bare.
#[test]
fn shell_quote_quotes_only_what_needs_it() {
    assert_eq!(super::shell_quote("main.php"), "main.php");
    assert_eq!(super::shell_quote("main app.php"), "'main app.php'");
    assert_eq!(super::shell_quote("a'b"), "'a'\\''b'");
    assert_eq!(super::shell_quote(""), "''");
    assert_eq!(super::shell_quote("a;b"), "'a;b'");
    assert_eq!(super::shell_quote("~"), "'~'");
    assert_eq!(super::shell_quote("--define=FOO"), "--define=FOO");
}

/// The `help:` line is a command too: a path with spaces must be quoted there as well.
#[test]
fn renderer_quotes_the_entry_in_a_flag_help_line() {
    let outcome = Outcome {
        entry: "main app.php".to_string(),
        files_total: 1,
        files_autoloaded: 0,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        strict_php: false,
        fail_on: FailOn::Blocking,
        build_options: vec![],
        findings: vec![Finding {
            tier: Tier::Blocking,
            site: None,
            symbol: "PHP profile".to_string(),
            message: "the profile floor requires PHP 8.4".to_string(),
            remediation: Remediation::Flag {
                flag: "--php-version 8.4".to_string(),
            },
            vendor_only: false,
        }],
    };
    let text = report::render_text(&outcome, true, FailOn::Blocking);
    assert!(
        text.contains("help: compile with elephc build 'main app.php' --php-version 8.4"),
        "{text:?}"
    );
}

/// A failed `--fail-on=blocking` scan leaves advisory findings at exit 0, and one proven
/// blocker flips the exit to 2.
#[test]
fn exit_code_follows_the_fail_on_threshold() {
    let blocker = Outcome {
        entry: "app.php".to_string(),
        files_total: 1,
        files_autoloaded: 0,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
        strict_php: false,
        fail_on: FailOn::Blocking,
        build_options: vec![],
        findings: vec![Finding {
            tier: Tier::Blocking,
            site: None,
            symbol: "PHP profile".to_string(),
            message: "blocked".to_string(),
            remediation: Remediation::Flag {
                flag: "--php-version 8.4".to_string(),
            },
            vendor_only: false,
        }],
    };
    assert_eq!(report::exit_code(&blocker, FailOn::Blocking), 2);
    let advisory_only = Outcome {
        strict_php: false,
        fail_on: FailOn::Blocking,
        build_options: vec![],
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
        files_total: 1,
        files_autoloaded: 0,
        files_withheld: 0,
        php: "8.5".to_string(),
        target: "macos-aarch64".to_string(),
    };
    assert_eq!(report::exit_code(&advisory_only, FailOn::Blocking), 0);
    assert_eq!(report::exit_code(&advisory_only, FailOn::Advisory), 2);
}
