//! Purpose:
//! Terminal and machine renderers for the scan report: the human text layout (sections by
//! severity, `kind[site]: message` grammar, separator lines between sections), the JSON
//! report, and the `--fail-on` exit threshold.
//!
//! Called from:
//! - `crate::scanner::run()`, which prints the text, optionally writes the JSON sidecar,
//!   then returns [`exit_code`].
//!
//! Key details:
//! - The text layout is byte-stable in plain mode (piped, `--quiet`, `--color=never`):
//!   decoration only adds glyphs, colors, and the contextual `help:` lines that an
//!   interactive terminal gets. Stripping ANSI from a decorated report reproduces the
//!   plain report — the same contract the CLI help rendering keeps.
//! - Tiers with no findings are omitted; the `Result:` line always carries every count.
//! - Decoration follows `crate::progress::is_decorated()` and uses `console::style` with
//!   the roles the current diagnostics use (red/yellow/dim), until the Ember terminal
//!   styling layer (PR #2637) retints them through semantic roles.

use std::io::BufWriter;

use super::{Finding, FailOn, Outcome, Remediation, Tier};

/// Section label for one tier.
fn section_label(tier: Tier) -> &'static str {
    match tier {
        Tier::Blocking => "blockers",
        Tier::Unscannable => "unscannable",
        Tier::Stub => "stubs",
        Tier::Package => "packages",
    }
}

/// Every finding grouped in severity order, one `(tier, findings)` pair per tier that
/// has findings, so empty sections disappear from every renderer.
fn groups(outcome: &Outcome) -> Vec<(Tier, Vec<&Finding>)> {
    let mut groups = Vec::new();
    for tier in [Tier::Blocking, Tier::Unscannable, Tier::Stub, Tier::Package] {
        let matches: Vec<&Finding> = outcome
            .findings
            .iter()
            .filter(|finding| finding.tier == tier)
            .collect();
        if !matches.is_empty() {
            groups.push((tier, matches));
        }
    }
    groups
}

/// Count text for the `Result:` line, in report order.
fn result_line(outcome: &Outcome) -> String {
    let counts: Vec<String> = vec![
        (Tier::Blocking, "blockers"),
        (Tier::Unscannable, "unscannable"),
        (Tier::Stub, "stubs"),
        (Tier::Package, "packages"),
    ]
    .into_iter()
    .map(|(tier, label)| {
        format!(
            "{} {label}",
            outcome
                .findings
                .iter()
                .filter(|finding| finding.tier == tier)
                .count()
        )
    })
    .collect();
    counts.join(" · ")
}

/// Source location text for one finding; site-less needs name where they were seen.
fn site_text(outcome: &Outcome, finding: &Finding) -> String {
    match finding.site {
        Some(span) if span.line > 0 => match span.source_path() {
            Some(path) => format!("{path}:{}:{}", span.line, span.col),
            None => format!("{}:{}:{}", outcome.entry, span.line, span.col),
        },
        // A withheld file's symbol IS its path; a vendor-only need names the autoload
        // closure; everything else happened in the entry program.
        _ if finding.tier == Tier::Unscannable => finding.symbol.clone(),
        _ if finding.vendor_only => "autoload".to_string(),
        _ => outcome.entry.clone(),
    }
}

/// Writes the text report to stdout under the current decoration policy.
pub(crate) fn print_text(outcome: &Outcome, fail_on: FailOn) {
    use std::io::Write as _;
    let _ = std::io::stdout()
        .write_all(render_text(outcome, crate::progress::is_decorated(), fail_on).as_bytes());
    let _ = std::io::stdout().flush();
}

/// Builds the full text report; shared by the printer and the layout tests.
pub(super) fn render_text(outcome: &Outcome, decorated: bool, fail_on: FailOn) -> String {
    use std::fmt::Write as _;
    let mut text = String::new();
    let _ = writeln!(text, "Scan {}", outcome.entry);
    let _ = writeln!(
        text,
        "  {} files in the include closure · {} scanned · {} withheld",
        outcome.files_scanned + outcome.files_withheld,
        outcome.files_scanned,
        outcome.files_withheld
    );
    let _ = writeln!(
        text,
        "  PHP {} · {} · strict_php {} · schema_version 1",
        outcome.php,
        outcome.target,
        if outcome.strict_php { "on" } else { "off" }
    );
    let _ = writeln!(
        text,
        "  scope: full analysis (frontend + type checker) · capability sweep"
    );
    let _ = writeln!(text);
    for (index, (tier, tier_findings)) in groups(outcome).into_iter().enumerate() {
        if index > 0 {
            let _ = writeln!(text);
            let _ = writeln!(text, "  {}", "\u{2500}".repeat(24));
        }
        let count = tier_findings.len();
        let _ = writeln!(
            text,
            "{}",
            console::style(format!("\u{25b8} {} · {count}", section_label(tier))).bold()
        );
        for finding in tier_findings {
            let line = format!(
                "{}[{}]: {}",
                tier.kind(),
                site_text(outcome, finding),
                finding.message
            );
            let _ = writeln!(text, "{}", painted_glyph_line(finding, &line, decorated));
            if decorated {
                if let Some(help) = help_line(outcome, finding) {
                    let _ = writeln!(
                        text,
                        "  {} {}",
                        console::style("help:").blue(),
                        console::style(help).dim()
                    );
                }
            }
        }
    }
    let _ = writeln!(text);
    let _ = writeln!(text, "Result: {}", result_line(outcome));
    let flags: Vec<&str> = outcome
        .findings
        .iter()
        .filter_map(|finding| match &finding.remediation {
            // A `--with-` flag is only correct on the build line for a capability the
            // build cannot detect statically; package needs are met with
            // `elephc native add`, never with a flag.
            Remediation::Flag { flag } => Some(flag.as_str()),
            Remediation::Package { .. } => None,
            Remediation::Manual { .. } => None,
        })
        .collect();
    if flags.is_empty() {
        let _ = writeln!(text, "Compiles as: elephc build {}", outcome.entry);
    } else {
        let _ = writeln!(
            text,
            "Compiles as: elephc build {} {}",
            outcome.entry,
            flags.join(" ")
        );
    }
    let packages = packages_needed(outcome);
    if !packages.is_empty() {
        let _ = writeln!(text, "Declare first: elephc native add {}", packages.join(" "));
    }
    let _ = writeln!(text, "exit {} (--fail-on={})", exit_code(outcome, fail_on), fail_on_name(fail_on));
    text
}

/// Glyph and color for one finding line under the current decoration policy.
fn painted_glyph_line(finding: &Finding, line: &str, decorated: bool) -> String {
    use console::Style;
    if !decorated {
        return line.to_string();
    }
    match finding.tier {
        Tier::Blocking => format!("{} {}", Style::new().red().bold().apply_to("\u{2717}"), Style::new().red().bold().apply_to(line)),
        Tier::Stub => format!("{} {}", Style::new().yellow().bold().apply_to("\u{26a0}"), Style::new().yellow().bold().apply_to(line)),
        Tier::Package => format!("{} {}", Style::new().blue().apply_to("\u{2022}"), Style::new().blue().apply_to(line)),
        Tier::Unscannable => format!("{} {}", Style::new().dim().apply_to("\u{2022}"), Style::new().dim().apply_to(line)),
    }
}

/// The contextual `help:` text for one finding, matching the colorized diagnostic shape.
fn help_line(outcome: &Outcome, finding: &Finding) -> Option<String> {
    match &finding.remediation {
        Remediation::Package { packages, flag } => {
            let mut text = format!("declare it with 'elephc native add {}'", packages.join(" "));
            if let Some(flag) = flag {
                text.push_str(&format!(" (--with-{flag} covers dynamic or eval reach)"));
            }
            Some(text)
        }
        Remediation::Flag { flag } => Some(format!(
            "compile with elephc build {} {}",
            outcome.entry, flag
        )),
        Remediation::Manual { hint } => Some(hint.clone()),
    }
}

/// Every managed package the findings need, in first-seen order.
fn packages_needed(outcome: &Outcome) -> Vec<&'static str> {
    let mut packages: Vec<&'static str> = Vec::new();
    for finding in &outcome.findings {
        if let Remediation::Package { packages: needed, .. } = &finding.remediation {
            for package in needed {
                if !packages.contains(package) {
                    packages.push(package);
                }
            }
        }
    }
    packages
}

/// Returns the process exit code under the `--fail-on` threshold.
pub(crate) fn exit_code(outcome: &Outcome, fail_on: FailOn) -> i32 {
    let failing = outcome
        .findings
        .iter()
        .any(|finding| fail_on.fails(finding.tier));
    if failing {
        2
    } else {
        0
    }
}

/// The `--fail-on` value as the CLI spells it, for the trailing report line.
fn fail_on_name(fail_on: FailOn) -> &'static str {
    match fail_on {
        FailOn::Blocking => "blocking",
        FailOn::Stub => "stub",
        FailOn::Advisory => "advisory",
    }
}

/// Builds the shared report payload: the JSON sidecar and the HTML page carry the same
/// document, so the two projections can never disagree.
pub(super) fn report_json(outcome: &Outcome) -> serde_json::Value {
    let mut source_cache: std::collections::HashMap<String, Option<Vec<String>>> =
        std::collections::HashMap::new();
    let findings: Vec<serde_json::Value> = outcome
        .findings
        .iter()
        .map(|finding| {
            let (packages, flags): (Vec<&str>, Vec<String>) = match &finding.remediation {
                Remediation::Package { packages, .. } => (packages.to_vec(), Vec::new()),
                Remediation::Flag { flag } => (Vec::new(), vec![flag.clone()]),
                Remediation::Manual { .. } => (Vec::new(), Vec::new()),
            };
            let mut value = serde_json::json!({
                "tier": match finding.tier {
                    Tier::Blocking => "blocking",
                    Tier::Unscannable => "unscannable",
                    Tier::Stub => "stub",
                    Tier::Package => "package",
                },
                "symbol": finding.symbol,
                "message": finding.message,
                "remediation": {
                    "packages": packages,
                    "flags": flags,
                },
            });
            if let Some(help) = help_line(outcome, finding) {
                value["help"] = serde_json::json!(help);
            }
            if let Some(span) = finding.site.filter(|span| span.line > 0) {
                let file = span.source_path().unwrap_or_else(|| outcome.entry.clone());
                if let Some(text) = source_line(&mut source_cache, &file, span.line) {
                    value["source"] = serde_json::json!(text);
                }
                value["site"] = serde_json::json!({
                    "file": file,
                    "line": span.line,
                    "col": span.col,
                });
            } else {
                // Site-less findings carry the same label the text report prints
                // (entry program, autoload closure, or the withheld path).
                value["label"] = serde_json::json!(site_text(outcome, finding));
            }
            value
        })
        .collect();
    serde_json::json!({
        "schema_version": 1,
        "tool": "elephc-scan",
        "entry": outcome.entry,
        "profile": {
            "php": outcome.php,
            "target": outcome.target,
            "strict_php": outcome.strict_php,
        },
        "files": {
            "total": outcome.files_scanned + outcome.files_withheld,
            "scanned": outcome.files_scanned,
            "unscannable": outcome.files_withheld,
        },
        "fail_on": fail_on_name(outcome.fail_on),
        "exit": exit_code(outcome, outcome.fail_on),
        "findings": findings,
        "summary": {
            "blockers": outcome.findings.iter().filter(|f| f.tier == Tier::Blocking).count(),
            "stubs": outcome.findings.iter().filter(|f| f.tier == Tier::Stub).count(),
            "packages": outcome.findings.iter().filter(|f| f.tier == Tier::Package).count(),
            "unscannable": outcome.files_withheld,
        },
    })
}

/// Returns the source line at `line` (1-based), reading each file at most once per
/// report; unreadable files simply omit the context.
fn source_line(
    cache: &mut std::collections::HashMap<String, Option<Vec<String>>>,
    file: &str,
    line: u32,
) -> Option<String> {
    let lines = cache
        .entry(file.to_string())
        .or_insert_with(|| std::fs::read_to_string(file).ok().map(|text| {
            text.lines().map(str::to_string).collect::<Vec<_>>()
        }));
    let lines = lines.as_ref()?;
    let index = usize::try_from(line).ok()?.checked_sub(1)?;
    lines.get(index).cloned()
}

/// Writes the machine-readable report with a stable schema, for CI consumers.
pub(crate) fn write_json(outcome: &Outcome, path: &str) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let writer = BufWriter::new(file);
    serde_json::to_writer_pretty(writer, &report_json(outcome))?;
    Ok(())
}
