//! Purpose:
//! `elephc scan`: the single analysis command. Runs the compiler pipeline end to end
//! through its analysis path — full type checker included, no codegen — and reports what
//! a full build needs (managed native packages, capability flags) plus the blockers the
//! pipeline proves, as findings with source sites.
//!
//! Called from:
//! - `crate::entry::run()` when the parsed command is `build` with [`cli::CliConfig::scan`].
//!
//! Key details:
//! - Scan DELEGATES to the pipeline: [`run`] activates scanner state and calls
//!   [`crate::pipeline::compile`]; every stage keeps its house diagnostics and exits, so
//!   a scan inherits the exact failure semantics of the analysis path (exit 1 with the
//!   compiler's own `error[line:col]:` line, first proven problem first). The sweep is
//!   collected at the pre-prelude stage ([`collect_sweep`], called by the pipeline right
//!   after the autoload prelude probe), where the AST still holds only the user's code —
//!   the same stage the build consults for prelude decisions, so need detection cannot
//!   drift from build's own decisions.
//! - The pipeline's analysis terminal ([`finish`], called from the `check_only` branch)
//!   prints the report, optionally writes the JSON sidecar, and exits: 0 when nothing
//!   meets the threshold, 2 when findings meet `--fail-on`.
//! - A capability without a managed package is auto-linked by `build`, so it is not a
//!   finding; a capability served by a managed package is a `packages` finding. Floor
//!   violations become `blockers` findings ([`push_blocker`], not aborts); checker
//!   refusals keep the pipeline's own exit 1. Scan never claims more than the pipeline
//!   proved; `build` remains the artifact author of record.
//! - `check` is folded into this command (the `elephc check` token is removed from the
//!   CLI; the `--check` flag stays as a migration aid for process-level suites). The
//!   migration hint lives in `crate::cli::unknown_command_message`.

use std::collections::HashSet;
use std::sync::Mutex;

use crate::cli::CliConfig;
use crate::errors::CompileError;
use crate::parser::ast::Stmt;
use crate::span::Span;

mod html;
mod report;
mod stubs;
mod sweep;
#[cfg(test)]
mod tests;

/// Severity tiers a scan finding can take, ordered by how much they gate a build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tier {
    /// A full build is proven to fail (PHP profile floor today; checker refusals keep
    /// the pipeline's own exit 1).
    Blocking,
    /// A file could not be analyzed because another file broke first.
    Unscannable,
    /// The construct compiles and throws at run time (runtime stub surfaces).
    Stub,
    /// A build prerequisite: a managed native package the project must declare.
    Package,
}

impl Tier {
    /// Diagnostic kind for the `kind[site]: message` report grammar.
    pub(crate) fn kind(self) -> &'static str {
        match self {
            Tier::Blocking => "error",
            Tier::Unscannable => "blocked",
            Tier::Stub => "stub",
            Tier::Package => "package",
        }
    }
}

/// The lowest tier `--fail-on` treats as a failure exit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FailOn {
    /// Only proven blockers fail the scan.
    #[default]
    Blocking,
    /// Blockers and runtime stubs fail the scan.
    Stub,
    /// Any finding fails the scan.
    Advisory,
}

impl FailOn {
    /// Parses the `--fail-on` value.
    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "blocking" => Ok(Self::Blocking),
            "stub" => Ok(Self::Stub),
            "advisory" => Ok(Self::Advisory),
            other => Err(format!(
                "invalid --fail-on '{other}' (expected blocking|stub|advisory)"
            )),
        }
    }

    /// Whether one finding's tier meets or exceeds the threshold.
    pub(crate) fn fails(self, tier: Tier) -> bool {
        match self {
            FailOn::Blocking => matches!(tier, Tier::Blocking | Tier::Unscannable),
            FailOn::Stub => !matches!(tier, Tier::Package),
            FailOn::Advisory => true,
        }
    }
}

/// One remediation a finding names.
#[derive(Clone, Debug)]
pub(crate) enum Remediation {
    /// Declare the managed native package before building.
    Package {
        /// Managed package names, in the order `elephc native add` takes them.
        packages: Vec<&'static str>,
        /// The `--with-` flag that would force the same capability, when one exists.
        flag: Option<&'static str>,
    },
    /// Pass a capability flag; the surface is not statically detectable.
    Flag {
        /// The spelling the CLI accepts, e.g. `--with-regex`.
        flag: String,
    },
    /// No flag fixes it: the user code carries the refusal, so the report prints a
    /// manual hint instead.
    Manual {
        /// The hint text printed after `help:`.
        hint: String,
    },
}

impl Remediation {
    /// The capability flag the remediation names, when it carries one.
    pub(crate) fn flag(&self) -> Option<&str> {
        match self {
            Remediation::Package { flag, .. } => flag.as_deref(),
            Remediation::Flag { flag } => Some(flag.as_str()),
            Remediation::Manual { .. } => None,
        }
    }
}

/// One scan finding: what was used, where, and what to do about it.
#[derive(Clone, Debug)]
pub(crate) struct Finding {
    /// Severity tier.
    pub tier: Tier,
    /// Source position of the best-attributed use; `None` for needs the entry file
    /// does not itself spell (composer-autoloaded vendor source).
    pub site: Option<Span>,
    /// The symbol or surface that triggered the finding, spelled as PHP writes it.
    pub symbol: String,
    /// The requirement, phrased to complete a `kind[site]:` diagnostic sentence.
    pub message: String,
    /// What makes the build succeed.
    pub remediation: Remediation,
    /// Whether the use was reached only through composer-autoloaded source; the report
    /// labels such site-less findings `autoload` instead of naming the entry file.
    pub vendor_only: bool,
}

/// The full scan result handed to the renderers.
pub(crate) struct Outcome {
    /// The entry file scanned.
    pub entry: String,
    /// Static file closure count: the entry plus every resolved include.
    pub files_scanned: usize,
    /// Files withheld because an upstream file broke analysis (always 0 today).
    pub files_withheld: usize,
    /// The PHP compatibility profile the sweep assumed.
    pub php: String,
    /// The compile target the advisories assume.
    pub target: String,
    /// Whether the analysis ran under `--strict-php`.
    pub strict_php: bool,
    /// The `--fail-on` threshold the reported exit reflects.
    pub fail_on: FailOn,
    /// Every finding, sorted deterministically.
    pub findings: Vec<Finding>,
}

/// The live scan session, carried by the pipeline stages.
struct Active {
    entry: String,
    php: String,
    target: String,
    strict_php: bool,
    fail_on: FailOn,
    json: Option<String>,
    html: Option<String>,
    findings: Vec<Finding>,
    /// Include-closure files that failed to parse: canonical path -> diagnostic.
    broken: Vec<(String, Span, String)>,
    /// Files withheld from analysis because a broken file sits in their include
    /// chain: canonical path -> the root broken file's display path.
    withheld: Vec<(String, String)>,
    /// Every spelling (resolved and canonical) of the broken and withheld paths, used
    /// to drop their statements wherever the resolver registered them.
    held_keys: Vec<String>,
}

impl Active {
    /// Builds the outcome for the renderer, given the pipeline's file counts. Findings
    /// are sorted deterministically here, so pipeline-collected (checker, floor) and
    /// sweep-collected findings land in one stable order.
    fn outcome(&self, files_scanned: usize) -> Outcome {
        let tier_order =
            |tier: Tier| match tier {
                Tier::Blocking => 0u8,
                Tier::Unscannable => 1,
                Tier::Stub => 2,
                Tier::Package => 3,
            };
        let mut findings = self.findings.clone();
        // Withheld closure files: the broken file carries its diagnostic, the files
        // behind it name the root cause.
        for (path, span, message) in &self.broken {
            findings.push(Finding {
                tier: Tier::Unscannable,
                site: if span.line > 0 { Some(*span) } else { None },
                symbol: path.clone(),
                message: format!("failed to parse: {message}"),
                remediation: Remediation::Manual {
                    hint: "fix the file so the closure can be analyzed".to_string(),
                },
                vendor_only: false,
            });
        }
        for (path, root) in &self.withheld {
            findings.push(Finding {
                tier: Tier::Unscannable,
                site: None,
                symbol: path.clone(),
                message: format!("analysis withheld, because {root} failed to parse"),
                remediation: Remediation::Manual {
                    hint: "fix the root file first; this file cannot be analyzed alone"
                        .to_string(),
                },
                vendor_only: false,
            });
        }
        findings.sort_by(|left, right| {
            (
                tier_order(left.tier),
                left.site.map(|span| (span.line, span.col)).unwrap_or((0, 0)),
                left.symbol.clone(),
                left.message.clone(),
            )
                .cmp(&(
                    tier_order(right.tier),
                    right.site.map(|span| (span.line, span.col)).unwrap_or((0, 0)),
                    right.symbol.clone(),
                    right.message.clone(),
                ))
        });
        Outcome {
            entry: self.entry.clone(),
            files_scanned,
            files_withheld: self.broken.len() + self.withheld.len(),
            php: self.php.clone(),
            target: self.target.clone(),
            strict_php: self.strict_php,
            fail_on: self.fail_on,
            findings,
        }
    }
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

/// Runs the scan command: activates the scanner state and lets the pipeline run its
/// analysis path. [`pipeline::compile`] either exits through [`finish`] or aborts with
/// its own fatal and exit 1, so this never returns on success.
pub(crate) fn run(mut config: CliConfig) -> i32 {
    let entry = config.filename.clone();
    let php = config.php_version.spelling().to_string();
    let target = config.target.to_string();
    let mut session = ACTIVE.lock().expect("scan session lock");
    *session = Some(Active {
        entry,
        php,
        target,
        strict_php: config.strict_php,
        fail_on: config.scan_fail_on,
        json: config.scan_json.clone(),
        html: config.scan_html.clone(),
        findings: Vec::new(),
        broken: Vec::new(),
        withheld: Vec::new(),
        held_keys: Vec::new(),
    });
    drop(session);
    // Analysis-only: the artifact plan is skipped exactly as `--check` did it.
    config.check_only = true;
    crate::pipeline::compile(config);
    0
}

/// Collects the catalog sweep over the pre-prelude program, from the pipeline right
/// after the autoload prelude probe. `forced` holds the `--with-*` names the command
/// line activated, so a user-forced capability stops being an advisory.
pub(crate) fn collect_sweep(program: &[Stmt], autoloaded: &crate::autoload::prelude_probe::AutoloadedPreludes, forced: &HashSet<String>) {
    let findings = sweep::sweep(program, autoloaded, forced);
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    active.findings.extend(findings);
}

/// Adds one blocker finding from a pipeline refusal (the PHP profile floor, or one
/// checker refusal of the bundled set).
pub(crate) fn push_blocker(error: &CompileError, symbol: &str) {
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    active.findings.push(Finding {
        tier: Tier::Blocking,
        site: if error.span.line > 0 { Some(error.span) } else { None },
        symbol: symbol.to_string(),
        message: error.message.clone(),
        remediation: Remediation::Manual {
            hint: "fix the reported refusal; the analysis stops here".to_string(),
        },
        vendor_only: false,
    });
}

/// Whether a scan session is running: resolver hooks gate their scan-only behavior on
/// this answer so a build behaves exactly as before.
pub(crate) fn session_active() -> bool {
    ACTIVE.lock().map(|guard| guard.is_some()).unwrap_or(false)
}

/// Records an included file that failed to parse, plus every file on the include
/// chain above it (the path from the entry to the broken file) as withheld from
/// analysis. Called from the resolver's include processing in scan mode.
pub(crate) fn record_broken_file(path: &std::path::Path, error: &CompileError, chain: &[std::path::PathBuf]) {
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    let display = path.display().to_string();
    let canonical = path
        .canonicalize()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| display.clone());
    // The broken row is recorded once, but every parse failure still contributes its
    // ancestor chain: a later independent subtree that includes the same broken file
    // must name its own chain as withheld.
    if !active
        .broken
        .iter()
        .any(|(path, _, _)| *path == display)
    {
        let diagnostic = error.message.clone();
        active.broken.push((display.clone(), error.span, diagnostic));
    }
    for key in [&display, &canonical] {
        if !active.held_keys.contains(key) {
            active.held_keys.push(key.clone());
        }
    }
    for ancestor in chain {
        let ancestor_display = ancestor.display().to_string();
        let ancestor_canonical = ancestor
            .canonicalize()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| ancestor_display.clone());
        for key in [&ancestor_display, &ancestor_canonical] {
            if !active.held_keys.contains(key) {
                active.held_keys.push(key.clone());
            }
        }
        if active.withheld.iter().any(|(path, _)| *path == ancestor_display) {
            continue;
        }
        active.withheld.push((ancestor_display, display.clone()));
    }
}

/// Removes the statements of withheld closure files from the program, so the checker
/// verifies only the healthy subgraph instead of refusing names the broken file owned.
pub(crate) fn drop_withheld(program: &mut Vec<Stmt>) {
    let held: HashSet<String> = {
        let session = ACTIVE.lock().expect("scan session lock");
        let Some(active) = session.as_ref() else {
            return;
        };
        active.held_keys.iter().cloned().collect()
    };
    if held.is_empty() {
        return;
    }
    program.retain(|stmt| {
        stmt.span
            .source_path()
            .is_none_or(|path| !held.contains(path.as_str()))
    });
}

/// Adds one blocker finding for the PHP profile floor: the remediation is the flag that
/// selects a compatible profile.
pub(crate) fn push_profile_blocker(error: &CompileError) {
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    active.findings.push(Finding {
        tier: Tier::Blocking,
        site: if error.span.line > 0 { Some(error.span) } else { None },
        symbol: "PHP profile".to_string(),
        message: error.message.clone(),
        remediation: Remediation::Flag {
            flag: "--php-version <PROFILE>".to_string(),
        },
        vendor_only: false,
    });
}

/// Adds one blocker finding for a backend refusal that carries no source span (EIR
/// validation), naming the function when the lowering retained it.
pub(crate) fn push_validation(symbol: String, message: String) {
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    active.findings.push(Finding {
        tier: Tier::Blocking,
        site: None,
        symbol,
        message,
        remediation: Remediation::Manual {
            hint: "the lowering rejected this shape; adjust the program".to_string(),
        },
        vendor_only: false,
    });
}

/// Hand-scoped drain used by the scanner: removes and returns every refusal collected
/// during the current run, in emission order.
pub(crate) fn drain_lowering_refusals() -> Vec<CompileError> {
    crate::ir_lower::drain_scan_refusals()
}

/// The analysis terminal called from the pipeline's `check_only` branch when a scan is
/// running: prints the report, writes the JSON sidecar when asked, and exits with the
/// `--fail-on` code.
pub(crate) fn finish(files_scanned: usize) -> ! {
    let session = {
        let mut lock = ACTIVE.lock().expect("scan session lock");
        lock.take()
    };
    let Some(session) = session else {
        eprintln!("error: internal: the scan terminal ran without an active session");
        std::process::exit(1);
    };
    let outcome = session.outcome(files_scanned);
    crate::progress::clear();
    report::print_text(&outcome, session.fail_on);
    if let Some(path) = &session.json {
        if let Err(error) = report::write_json(&outcome, path) {
            eprintln!("error: cannot write the scan report to '{path}': {error}");
            std::process::exit(1);
        }
        eprintln!("scan report written to {path}");
    }
    if let Some(path) = &session.html {
        if let Err(error) = html::write_html(&outcome, path) {
            eprintln!("error: cannot write the scan page to '{path}': {error}");
            std::process::exit(1);
        }
        eprintln!("scan page written to {path}");
    }
    std::process::exit(report::exit_code(&outcome, session.fail_on))
}
