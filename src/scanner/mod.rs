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
//!   [`crate::pipeline::compile`]. Stages that cannot produce a program (entry parse,
//!   resolver fatal, unsupported target) keep the compiler's own `error[line:col]:` line
//!   and exit 1; the profile floor, the checker bundle and EIR-lowering refusals become
//!   findings, and [`finish`] prints the full report and exits 0/2 by `--fail-on`. The
//!   sweep is collected at the pre-prelude stage ([`collect_sweep`], called by the
//!   pipeline right after the autoload prelude probe), where the AST still holds only the
//!   user's code — the same stage the build consults for prelude decisions, so need
//!   detection cannot drift from build's own decisions.
//! - The pipeline's analysis terminal ([`finish`], called from the `check_only` branch)
//!   prints the report, optionally writes the JSON sidecar, and exits: 0 when nothing
//!   meets the threshold, 2 when findings meet `--fail-on`.
//! - A capability without a managed package is auto-linked by `build`, so it is not a
//!   finding; a capability served by a managed package is a `packages` finding. The floor
//!   uses [`push_profile_blocker`]; checker and lowering refusals become `blockers`
//!   findings, and the typed link plan contributes packages the sweep cannot see. Scan
//!   never claims more than the pipeline proved; `build` remains the artifact author of
//!   record.
//! - `check` is folded into this command (the `elephc check` token is removed from the
//!   CLI; the `--check` flag stays as a migration aid for process-level suites). The
//!   migration hint lives in `crate::cli::unknown_command_message`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::cli::CliConfig;
use crate::errors::CompileError;
use crate::parser::ast::StmtKind;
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
    /// File closure count: the entry, every resolved include and every Composer-autoloaded
    /// file, healthy or not.
    pub files_total: usize,
    /// Subset of the closure loaded by the Composer autoload pass.
    pub files_autoloaded: usize,
    /// Unscannable files: broken includes and withheld include-chain ancestors,
    /// deduplicated by canonical path.
    pub files_withheld: usize,
    /// The PHP compatibility profile the sweep assumed.
    pub php: String,
    /// The compile target the advisories assume.
    pub target: String,
    /// Whether the analysis ran under `--strict-php`.
    pub strict_php: bool,
    /// The `--fail-on` threshold the reported exit reflects.
    pub fail_on: FailOn,
    /// Shell-formatted options the scan was invoked with, repeated by the build command.
    pub build_options: Vec<String>,
    /// Every finding, sorted deterministically.
    pub findings: Vec<Finding>,
}

/// The live scan session, carried by the pipeline stages.
struct Active {
    entry: String,
    php: String,
    target: String,
    target_kind: crate::codegen::platform::Target,
    strict_php: bool,
    fail_on: FailOn,
    /// Whether the report itself gets glyphs, rules and help lines: stdout must be a
    /// terminal and `--quiet` must be off.
    interactive: bool,
    /// Shell-formatted options the scan was invoked with, repeated by the build command.
    build_options: Vec<String>,
    json: Option<String>,
    html: Option<String>,
    /// Managed packages the user forced with `--with-*`; they survive dead-code
    /// reconciliation even when the same capability is only referenced by dead code.
    forced_packages: HashSet<String>,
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
    fn outcome(&self, files_total: usize, files_autoloaded: usize) -> Outcome {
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
            let lower = message.to_ascii_lowercase();
            let prefix = if lower.contains("not found")
                || lower.contains("cannot read")
                || lower.starts_with("autoload:")
            {
                "failed to load"
            } else {
                "failed to parse"
            };
            findings.push(Finding {
                tier: Tier::Unscannable,
                site: if span.line > 0 { Some(*span) } else { None },
                symbol: path.clone(),
                message: format!("{prefix}: {message}"),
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
        findings.sort_by_cached_key(|finding| {
            (
                tier_order(finding.tier),
                finding.site.map(|span| (span.line, span.col)).unwrap_or((0, 0)),
                finding.symbol.clone(),
                finding.message.clone(),
            )
        });
        Outcome {
            entry: self.entry.clone(),
            files_total,
            files_autoloaded,
            files_withheld: self.unscannable_files(),
            php: self.php.clone(),
            target: self.target.clone(),
            strict_php: self.strict_php,
            fail_on: self.fail_on,
            build_options: self.build_options.clone(),
            findings,
        }
    }
}

/// Quotes one command argument for display. Safe path/option characters stay bare; a
/// value with spaces or shell metacharacters is single-quoted.
pub(crate) fn shell_quote(arg: &str) -> String {
    if !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:@%+=,".contains(c))
    {
        return arg.to_string();
    }
    let escaped = arg.replace('\'', r"'\''");
    format!("'{escaped}'")
}

/// Reproduces the scan's result-affecting options on the suggested build command.
fn scan_build_options(config: &CliConfig) -> Vec<String> {
    let mut options = vec![format!(
        "--target {}",
        shell_quote(&config.target.to_string())
    )];
    // iOS cannot emit a standalone executable; the suggested build must be a valid
    // command, so it asks for the library mode the target supports.
    if config.target.is_ios() {
        options.push("--emit staticlib".to_string());
    }
    if config.php_version_provenance != crate::php_profile::Provenance::Default {
        options.push(format!(
            "--php-version {}",
            shell_quote(config.php_version.spelling())
        ));
    }
    if config.strict_php {
        options.push("--strict-php".to_string());
    }
    if config.strict_locals {
        options.push("--strict-locals".to_string());
    }
    let mut with_crates: Vec<&String> = config.with_crates.iter().collect();
    with_crates.sort();
    for flag in with_crates {
        options.push(format!("--with-{flag}"));
    }
    let mut defines: Vec<&String> = config.defines.iter().collect();
    defines.sort();
    for define in defines {
        options.push(format!("--define {}", shell_quote(define)));
    }
    for library in &config.extra_link_libs {
        options.push(format!("--link {}", shell_quote(library)));
    }
    for (key, value) in &config.ini_overrides {
        options.push(format!("--ini {}", shell_quote(&format!("{key}={value}"))));
    }
    options
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

/// Runs the scan command: activates the scanner state and lets the pipeline run its
/// analysis path. [`pipeline::compile`] either exits through [`finish`] or aborts with
/// its own fatal and exit 1, so this never returns on success.
pub(crate) fn run(mut config: CliConfig) -> i32 {
    if let Err(message) = validate_report_destinations(
        &config.filename,
        config.scan_json.as_deref(),
        config.scan_html.as_deref(),
        &[],
        &[],
    ) {
        eprintln!("error: {message}");
        return 1;
    }
    let entry = config.filename.clone();
    let php = config.php_version.spelling().to_string();
    let target = config.target.to_string();
    // Glyphs, rules and help lines are a layout choice, not a color choice: a terminal
    // stdout keeps them even under NO_COLOR/TERM=dumb. Only piped stdout or --quiet is plain.
    let interactive = !config.quiet && console::Term::stdout().is_term();
    let mut session = ACTIVE.lock().expect("scan session lock");
    *session = Some(Active {
        entry,
        php,
        target,
        target_kind: config.target.clone(),
        strict_php: config.strict_php,
        fail_on: config.scan_fail_on,
        interactive,
        build_options: scan_build_options(&config),
        json: config.scan_json.clone(),
        html: config.scan_html.clone(),
        forced_packages: HashSet::new(),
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
/// after the autoload prelude probe.
pub(crate) fn collect_sweep(
    program: &[Stmt],
    autoloaded: &crate::autoload::prelude_probe::AutoloadedPreludes,
) {
    let findings = sweep::sweep(program, autoloaded);
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    active.findings.extend(findings);
}

/// Adds the managed packages a forced `--with-*` flag activates, using the same
/// force-runtime-features and bridge tables the capability report uses. Flags are sorted
/// so shared-package ownership (and the report) is deterministic, and the forced set is
/// kept independently so dead-code reconciliation cannot drop it.
pub(crate) fn collect_forced_packages(forced: &HashSet<String>) {
    let mut flags: Vec<&String> = forced.iter().collect();
    flags.sort();
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    for flag in flags {
        let packages = crate::cli::native_packages_for_flag(flag);
        for package in packages {
            active.forced_packages.insert(package.to_string());
            let known = active.findings.iter().any(|finding| match &finding.remediation {
                Remediation::Package { packages, .. } => {
                    packages.iter().any(|known| *known == package)
                }
                Remediation::Flag { .. } | Remediation::Manual { .. } => false,
            });
            if known {
                continue;
            }
            active.findings.push(Finding {
                tier: Tier::Package,
                site: None,
                symbol: format!("--with-{flag}"),
                message: format!("the build links the managed package(s): {package}"),
                remediation: Remediation::Package {
                    packages: vec![package],
                    flag: None,
                },
                vendor_only: false,
            });
        }
    }
}

/// Rebuilds stub findings from the post-reachability program: a stub call in dead code
/// must not fail `--fail-on=stub` when the final build never reaches it.
pub(crate) fn refresh_stub_findings(
    program: &[Stmt],
    autoloaded: &crate::autoload::prelude_probe::AutoloadedPreludes,
) {
    let findings = sweep::sweep(program, autoloaded);
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    active.findings.retain(|finding| finding.tier != Tier::Stub);
    active
        .findings
        .extend(findings.into_iter().filter(|finding| finding.tier == Tier::Stub));
}

/// Adds one package finding per linked package the typed program requires. A package the
/// sweep already attributed is left alone; the sweep's site is better than a generic row.
pub(crate) fn push_required_packages(packages: &[&'static str], symbol: &str) {
    if packages.is_empty() {
        return;
    }
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    for package in packages {
        let known = active.findings.iter().any(|finding| match &finding.remediation {
            Remediation::Package { packages, .. } => packages.iter().any(|known| known == package),
            Remediation::Flag { .. } | Remediation::Manual { .. } => false,
        });
        if known {
            continue;
        }
        active.findings.push(Finding {
            tier: Tier::Package,
            site: None,
            symbol: symbol.to_string(),
            message: format!("the build links the managed package(s): {package}"),
            remediation: Remediation::Package {
                packages: vec![*package],
                flag: None,
            },
            vendor_only: false,
        });
    }
}

/// Drops package findings the final link plan does not require. The capability sweep and
/// the checker run before reachability pruning, so a package used only by dead code must
/// not become a `Declare first:` prerequisite. Forced `--with-*` packages stay: the user
/// explicitly requested them even when no live code reaches the capability.
pub(crate) fn reconcile_packages(final_packages: &[&'static str]) {
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    active.findings.retain_mut(|finding| {
        let Remediation::Package { packages, .. } = &mut finding.remediation else {
            return true;
        };
        if finding.symbol.starts_with("--with-") {
            return true;
        }
        packages.retain(|package| {
            final_packages.contains(package) || active.forced_packages.contains(*package)
        });
        if packages.is_empty() {
            return false;
        }
        finding.message = if finding.symbol == "required libraries"
            || finding.symbol == "runtime features"
        {
            format!(
                "the build links the managed package(s): {}",
                packages.join(", ")
            )
        } else {
            format!(
                "{} requires the managed package(s): {}",
                finding.symbol,
                packages.join(", ")
            )
        };
        true
    });
}

/// Adds one blocker finding from a pipeline refusal (the PHP profile floor, or one
/// checker refusal of the bundled set).
pub(crate) fn push_blocker(error: &CompileError, symbol: &str) {
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    if active.is_held_span(error.span) {
        return;
    }
    // A broken file may have declared the very name the checker could not resolve. Since
    // that file has no declaration list, the missing name is not proof that a healthy file
    // fails to build: downgrade undefined/unknown name errors to unscannable while any
    // broken include exists.
    let exact_root = error.span.source_path().and_then(|file| {
        active
            .broken
            .iter()
            .find(|(path, _, _)| path == &file)
            .map(|(path, _, _)| path.clone())
            .or_else(|| {
                active
                    .withheld
                    .iter()
                    .find(|(path, _)| path == &file)
                    .map(|(_, root)| root.clone())
            })
    });
    let mut broken_roots: Vec<String> = active
        .broken
        .iter()
        .map(|(path, _, _)| path.clone())
        .collect();
    broken_roots.sort();
    broken_roots.dedup();
    let root_description = if let Some(root) = exact_root {
        Some(format!("the broken include {root}"))
    } else if broken_roots.len() == 1 {
        Some(format!("the broken include {}", broken_roots[0]))
    } else if broken_roots.is_empty() {
        None
    } else {
        Some(format!(
            "one of the broken includes {}",
            broken_roots.join(", ")
        ))
    };
    let downgraded = root_description.is_some() && names_may_be_missing(&error.message);
    let (tier, message, hint) = if let (true, Some(root)) = (downgraded, root_description) {
        (
            Tier::Unscannable,
            format!("{} (possibly caused by {root})", error.message),
            "fix the broken include first; this name may be declared there".to_string(),
        )
    } else {
        (
            Tier::Blocking,
            error.message.clone(),
            "fix the reported refusal; the scan continues with the remaining findings"
                .to_string(),
        )
    };
    active.findings.push(Finding {
        tier,
        site: if error.span.line > 0 { Some(error.span) } else { None },
        symbol: symbol.to_string(),
        message,
        remediation: Remediation::Manual { hint },
        vendor_only: false,
    });
}

/// The `--manifest-path` suffix for native commands when the scanned entry belongs to a
/// project, so a remediation run from another directory still targets that project.
pub(crate) fn native_manifest_suffix(entry: &str) -> String {
    crate::native_deps::discover_for_source(Path::new(entry))
        .ok()
        .flatten()
        .filter(|project| project.manifest.exists())
        .map(|project| {
            format!(
                " --manifest-path {}",
                shell_quote(&project.manifest.display().to_string())
            )
        })
        .unwrap_or_default()
}

/// The manifest path of the project owning `entry`, for the JSON payload and HTML commands.
pub(crate) fn native_manifest_path(entry: &str) -> Option<String> {
    crate::native_deps::discover_for_source(Path::new(entry))
        .ok()
        .flatten()
        .filter(|project| project.manifest.exists())
        .map(|project| project.manifest.display().to_string())
}

/// Removes packages the manifest already declares (once their target artifact verifies),
/// and turns a declared-but-stale lock into the one command that repairs it instead of
/// another `native add`.
fn filter_declared_packages(
    findings: &mut Vec<Finding>,
    declared: &crate::native_deps::DeclaredPackages,
    target: &str,
    entry: &str,
) {
    let manifest_suffix = native_manifest_suffix(entry);
    let had_package_findings = findings
        .iter()
        .any(|finding| matches!(finding.remediation, Remediation::Package { .. }));
    let mut missing: Vec<(Option<Span>, String)> = Vec::new();
    findings.retain_mut(|finding| {
        let Remediation::Package { packages, .. } = &mut finding.remediation else {
            return true;
        };
        let mut keep = Vec::new();
        for package in packages.iter().copied() {
            if declared.packages.contains(package) {
                // A declared package is only removed when its target artifact really
                // verifies; a stale lock is covered by the single native-lock finding.
                if declared.ready.contains(package) || !declared.lock_fresh {
                    continue;
                }
                if !missing.iter().any(|(_, known)| known.as_str() == package) {
                    missing.push((finding.site, package.to_string()));
                }
                continue;
            }
            keep.push(package);
        }
        *packages = keep;
        if packages.is_empty() {
            return false;
        }
        finding.message = format!(
            "{} requires the managed package(s): {}",
            finding.symbol,
            packages.join(", ")
        );
        true
    });
    for (site, package) in missing {
        findings.push(Finding {
            tier: Tier::Package,
            site,
            symbol: "native artifact".to_string(),
            message: format!(
                "the build requires the declared package {package} but its {target} artifact is missing; run `elephc native install --locked --target {target}{manifest_suffix}`"
            ),
            remediation: Remediation::Manual {
                hint: format!("run `elephc native install --locked --target {target}{manifest_suffix}`"),
            },
            vendor_only: false,
        });
    }
    // A stale lock blocks the build whatever the declared set says, so report it
    // whenever a package finding exists, not only when a declared package was removed.
    if had_package_findings && !declared.lock_fresh && !declared.packages.is_empty() {
        findings.push(Finding {
            tier: Tier::Package,
            site: None,
            symbol: "native lock".to_string(),
            message: format!(
                "the project's native lock is stale; run `elephc native install --target {target}{manifest_suffix}`"
            ),
            remediation: Remediation::Manual {
                hint: format!("run `elephc native install --target {target}{manifest_suffix}`"),
            },
            vendor_only: false,
        });
    }
}

/// Rejects report destinations that would overwrite the entry, an included/autoloaded
/// source, or each other. Canonical paths make symlinks and relative spellings compare.
fn validate_report_destinations(
    entry: &str,
    json: Option<&str>,
    html: Option<&str>,
    included: &[PathBuf],
    autoloaded: &[PathBuf],
) -> Result<(), String> {
    let json_path = match json {
        Some(path) if path.is_empty() => return Err("--json needs a file path".to_string()),
        Some(path) => Some(PathBuf::from(path)),
        None => None,
    };
    let html_path = match html {
        Some(path) if path.is_empty() => return Err("--html needs a file path".to_string()),
        Some(path) => Some(PathBuf::from(path)),
        None => None,
    };
    if let (Some(json), Some(html)) = (&json_path, &html_path) {
        if crate::pipeline::artifact_io::same_file(json, html) {
            return Err("--json and --html must use different paths".to_string());
        }
    }
    let mut protected: Vec<PathBuf> = vec![PathBuf::from(entry)];
    protected.extend(included.iter().cloned());
    protected.extend(autoloaded.iter().cloned());
    for (flag, path) in [("--json", &json_path), ("--html", &html_path)] {
        if let Some(path) = path {
            if protected
                .iter()
                .any(|source| crate::pipeline::artifact_io::same_file(path, source))
            {
                return Err(format!("{flag} would overwrite a source file"));
            }
            reject_unsafe_report_destination(flag, path)?;
        }
    }
    Ok(())
}

/// Refuses a destination that is a symbolic link or an existing non-regular file (FIFO,
/// device, directory), matching the compiler artifact writer's policy.
fn reject_unsafe_report_destination(flag: &str, path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => Err(format!(
            "{flag} must not be a symbolic link: writing through it would overwrite its target"
        )),
        Ok(metadata) if !metadata.file_type().is_file() => {
            Err(format!("{flag} must name a regular file"))
        }
        Ok(_) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(())
        }
        Err(error) => Err(format!(
            "{flag} destination could not be inspected: {error}"
        )),
    }
}

/// One filesystem identity: the device/inode pair for an existing file, so hardlinks and
/// symlink parents collapse, or the parent-canonical path for a destination that does not
/// exist yet.
#[derive(Hash, PartialEq, Eq)]
enum FileIdentity {
    #[cfg(unix)]
    Inode(u64, u64),
    Normalized(PathBuf),
}

/// Returns the physical identity used by the closure and destination checks.
fn file_identity(path: &Path) -> FileIdentity {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(metadata) = std::fs::metadata(path) {
            return FileIdentity::Inode(metadata.dev(), metadata.ino());
        }
    }
    FileIdentity::Normalized(crate::pipeline::artifact_io::normalized(path))
}

/// Counts the unique physical files in a scan closure: the entry, resolved includes and
/// Composer-autoloaded files, with an included-and-autoloaded file or a hardlink counted
/// once.
pub(crate) fn closure_len(entry: &str, included: &[PathBuf], autoloaded: &[PathBuf]) -> usize {
    let mut paths: HashSet<FileIdentity> = HashSet::new();
    paths.insert(file_identity(Path::new(entry)));
    for path in included.iter().chain(autoloaded) {
        paths.insert(file_identity(path));
    }
    paths.len()
}

/// Counts the unique Composer-autoloaded files in the closure.
#[cfg(test)]
pub(crate) fn autoloaded_len(autoloaded: &[PathBuf]) -> usize {
    autoloaded
        .iter()
        .map(|path| file_identity(path))
        .collect::<HashSet<_>>()
        .len()
}

/// Whether a checker message names a declaration the checker could not find. Such a
/// name may live in the broken file, whose declarations cannot be listed.
fn names_may_be_missing(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "undefined class",
        "unknown class",
        "undefined function",
        "unknown function",
        "undefined constant",
        "unknown constant",
        "undefined type",
        "unknown type",
        "undefined method",
        "unknown method",
        "undefined trait",
        "unknown trait",
        "undefined enum",
        "unknown enum",
        "undefined interface",
        "unknown interface",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Whether a scan session is running: resolver hooks gate their scan-only behavior on
/// this answer so a build behaves exactly as before. A poisoned lock cannot be a scan
/// session, so the fallback is deliberately `false`: a build must never take a scan path.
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
    // must name its own chain as withheld. Compare canonical identities so two spellings
    // of one file do not duplicate the finding.
    let broken_identity = canonical_source_path(&display);
    if !active
        .broken
        .iter()
        .any(|(existing, _, _)| canonical_source_path(existing) == broken_identity)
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
        let ancestor_identity = canonical_source_path(&ancestor_display);
        if active
            .broken
            .iter()
            .any(|(path, _, _)| canonical_source_path(path) == ancestor_identity)
        {
            continue;
        }
        if active
            .withheld
            .iter()
            .any(|(path, _)| canonical_source_path(path) == ancestor_identity)
        {
            continue;
        }
        active.withheld.push((ancestor_display, display.clone()));
    }
}

/// Removes executable statements from withheld closure files, so the checker does not
/// refuse names the broken include owned. Parsed ancestors keep their DECLARATIONS: a healthy
/// file calling one must still resolve. Their bodies are checked and any blocker whose span
/// belongs to a withheld file is filtered by [`push_blocker`].
pub(crate) fn drop_withheld(program: &mut Vec<Stmt>) {
    let session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_ref() else {
        return;
    };
    if active.held_keys.is_empty() {
        return;
    }
    drop_held_statements(program, active);
}

/// Recursively drops withheld executable statements while keeping source declarations and
/// structural wrappers (include guards, namespace blocks and synthetic groups).
fn drop_held_statements(statements: &mut Vec<Stmt>, active: &Active) {
    statements.retain_mut(|statement| {
        let held = statement
            .span
            .source_path()
            .is_some_and(|path| active.is_held_path(&path));
        if held && !is_declaration(&statement.kind) && !is_structural(&statement.kind) {
            return false;
        }
        match &mut statement.kind {
            StmtKind::IncludeOnceGuard { body, .. }
            | StmtKind::NamespaceBlock { body, .. }
            | StmtKind::Synthetic(body) => drop_held_statements(body, active),
            _ => {}
        }
        true
    });
}

/// Whether a statement declares a symbol a healthy file may still reference.
fn is_declaration(kind: &StmtKind) -> bool {
    matches!(
        kind,
        StmtKind::FunctionDecl { .. }
            | StmtKind::FunctionVariantGroup { .. }
            | StmtKind::FunctionVariantMark { .. }
            | StmtKind::ConstDecl { .. }
            | StmtKind::ClassDecl { .. }
            | StmtKind::EnumDecl { .. }
            | StmtKind::PackedClassDecl { .. }
            | StmtKind::InterfaceDecl { .. }
            | StmtKind::TraitDecl { .. }
            | StmtKind::ExternFunctionDecl { .. }
    )
}

/// Whether a statement only carries other statements and must be traversed even when its
/// borrowed span points at a withheld file.
fn is_structural(kind: &StmtKind) -> bool {
    matches!(
        kind,
        StmtKind::IncludeOnceGuard { .. }
            | StmtKind::NamespaceBlock { .. }
            | StmtKind::Synthetic(_)
            // Namespace/import context markers are not executable code; dropping them
            // would re-scope the kept declarations of a withheld file.
            | StmtKind::NamespaceDecl { .. }
            | StmtKind::UseDecl { .. }
    )
}

impl Active {
    /// Whether a source path belongs to a broken or withheld file. Canonicalizing the
    /// span spelling makes `lib/a.php`, `./lib/a.php` and the resolver's absolute path agree.
    fn is_held_path(&self, path: &str) -> bool {
        if self.held_keys.iter().any(|key| key == path) {
            return true;
        }
        std::fs::canonicalize(path)
            .ok()
            .is_some_and(|canonical| {
                let canonical = canonical.display().to_string();
                self.held_keys.iter().any(|key| key == &canonical)
            })
    }

    /// Whether one diagnostic span points into a withheld file.
    fn is_held_span(&self, span: crate::span::Span) -> bool {
        span.source_path()
            .is_some_and(|path| self.is_held_path(&path))
    }

    /// Counts the distinct unscannable files by canonical path, so a file that is both
    /// broken and an ancestor of another broken file is counted once.
    fn unscannable_files(&self) -> usize {
        let mut files: HashSet<std::path::PathBuf> = HashSet::new();
        for (path, _, _) in &self.broken {
            files.insert(canonical_source_path(path));
        }
        for (path, _) in &self.withheld {
            files.insert(canonical_source_path(path));
        }
        files.len()
    }
}

/// Canonical identity of a source path for counting and withholding checks.
fn canonical_source_path(path: &str) -> std::path::PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| std::path::PathBuf::from(path))
}

/// Adds one blocker finding for the PHP profile floor: the remediation is the flag that
/// selects a compatible profile.
pub(crate) fn push_profile_blocker(error: &CompileError, required: &str) {
    let mut session = ACTIVE.lock().expect("scan session lock");
    let Some(active) = session.as_mut() else {
        return;
    };
    if active.is_held_span(error.span) {
        return;
    }
    active.findings.push(Finding {
        tier: Tier::Blocking,
        site: if error.span.line > 0 { Some(error.span) } else { None },
        symbol: "PHP profile".to_string(),
        message: error.message.clone(),
        remediation: Remediation::Flag {
            flag: format!("--php-version {required}"),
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
pub(crate) fn finish(
    files_total: usize,
    included: &[PathBuf],
    autoloaded: &[PathBuf],
) -> ! {
    let session = {
        let mut lock = ACTIVE.lock().expect("scan session lock");
        lock.take()
    };
    let Some(mut session) = session else {
        eprintln!("error: internal: the scan terminal ran without an active session");
        std::process::exit(1);
    };
    // A malformed manifest only matters when the program actually needs a native
    // package; an unused project-health problem must not fail an advisory scan.
    let needs_native = session
        .findings
        .iter()
        .any(|finding| matches!(finding.remediation, Remediation::Package { .. }));
    if needs_native {
        match crate::native_deps::declared_packages(Path::new(&session.entry), session.target_kind) {
            Ok(Some(declared)) => {
                filter_declared_packages(
                    &mut session.findings,
                    &declared,
                    &session.target,
                    &session.entry,
                );
            }
            Ok(None) => {}
            Err(message) => session.findings.push(Finding {
                tier: Tier::Package,
                site: None,
                symbol: "native manifest".to_string(),
                message,
                remediation: Remediation::Manual {
                    hint: "fix the native manifest; the build cannot resolve it".to_string(),
                },
                vendor_only: false,
            }),
        }
    }
    if let Err(message) = validate_report_destinations(
        &session.entry,
        session.json.as_deref(),
        session.html.as_deref(),
        included,
        autoloaded,
    ) {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
    // A broken nested include of an autoloaded file is registered in the autoload list
    // but was withheld, not analyzed: the coverage line must not count it.
    let held_identities: HashSet<FileIdentity> = session
        .broken
        .iter()
        .map(|(path, _, _)| file_identity(Path::new(path)))
        .chain(
            session
                .withheld
                .iter()
                .map(|(path, _)| file_identity(Path::new(path))),
        )
        .collect();
    let files_autoloaded = autoloaded
        .iter()
        .map(|path| file_identity(path))
        .filter(|identity| !held_identities.contains(identity))
        .collect::<HashSet<_>>()
        .len();
    let outcome = session.outcome(files_total, files_autoloaded);
    crate::progress::clear();
    // Stage every requested sidecar through the safe artifact writer (`O_EXCL` unique temp),
    // and publish only after both writes succeed, so a failed HTML write cannot leave a
    // JSON report claiming a clean exit for a process that exited 1.
    let mut json_stage: Option<PathBuf> = None;
    let mut html_stage: Option<PathBuf> = None;
    let cleanup = |json: &Option<PathBuf>, html: &Option<PathBuf>| {
        for path in [json, html].into_iter().flatten() {
            let _ = std::fs::remove_file(path);
        }
    };
    if let Some(path) = &session.json {
        let bytes = match report::json_bytes(&outcome) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("error: cannot write the scan report to '{path}': {error}");
                std::process::exit(1);
            }
        };
        match crate::pipeline::artifact_io::stage_artifact(Path::new(path), &bytes) {
            Ok(temporary) => json_stage = Some(temporary),
            Err(error) => {
                eprintln!("error: cannot write the scan report to '{path}': {error}");
                std::process::exit(1);
            }
        }
    }
    if let Some(path) = &session.html {
        let bytes = match html::html_bytes(&outcome) {
            Ok(bytes) => bytes,
            Err(error) => {
                cleanup(&json_stage, &html_stage);
                eprintln!("error: cannot write the scan page to '{path}': {error}");
                std::process::exit(1);
            }
        };
        match crate::pipeline::artifact_io::stage_artifact(Path::new(path), &bytes) {
            Ok(temporary) => html_stage = Some(temporary),
            Err(error) => {
                cleanup(&json_stage, &html_stage);
                eprintln!("error: cannot write the scan page to '{path}': {error}");
                std::process::exit(1);
            }
        }
    }
    if let (Some(target), Some(temporary)) = (&session.json, &json_stage) {
        if let Err(error) =
            crate::pipeline::artifact_io::publish_artifact(temporary, Path::new(target))
        {
            cleanup(&json_stage, &html_stage);
            eprintln!("error: cannot publish the scan report to '{target}': {error}");
            std::process::exit(1);
        }
        eprintln!("scan report written to {target}");
    }
    // On a case-insensitive filesystem two spellings that were absent during the up-front
    // check can become one file after the first publish. Re-check before the second.
    if let (Some(json), Some(html)) = (&session.json, &session.html) {
        if crate::pipeline::artifact_io::same_file(Path::new(json), Path::new(html)) {
            let _ = std::fs::remove_file(json);
            cleanup(&None, &html_stage);
            eprintln!("error: --json and --html must use different paths");
            std::process::exit(1);
        }
    }
    if let (Some(target), Some(temporary)) = (&session.html, &html_stage) {
        if let Err(error) =
            crate::pipeline::artifact_io::publish_artifact(temporary, Path::new(target))
        {
            if let Some(json) = &session.json {
                let _ = std::fs::remove_file(json);
            }
            cleanup(&json_stage, &html_stage);
            eprintln!("error: cannot publish the scan page to '{target}': {error}");
            std::process::exit(1);
        }
        eprintln!("scan page written to {target}");
    }
    report::print_text(&outcome, session.fail_on, session.interactive);
    std::process::exit(report::exit_code(&outcome, session.fail_on))
}
