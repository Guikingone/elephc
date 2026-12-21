//! Purpose:
//! Deduplicates Rust object members across multiple whole-archived bridges on macOS.
//! Keeps the platform-specific archive surgery separate from command rendering.
//!
//! Called from:
//! - `crate::linker` immediately before rendering a macOS linker command.
//!
//! Key details:
//! - Deduplication is best-effort and falls back to the original bridge archive.
//! - Only whole-archived bridge inputs participate; managed native archives are untouched.
//! - A surviving member that redefines `#[no_mangle]` exports of the same crate (embedded by
//!   two staticlibs under different crate hashes) has those globals localized with `ld -r`;
//!   a collision between different crates keeps the original archive and warns.
//! - Linux needs none of this: its link already passes `--allow-multiple-definition`.

use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::link_plan::{LinkItem, LinkOrigin, LinkPlan};

/// A possibly rewritten plan and the temporary directory that owns rewritten archives.
pub(super) struct PreparedArchives {
    /// Plan whose later whole-archive bridges may point at deduplicated copies.
    pub(super) plan: LinkPlan,
    scratch: Option<PathBuf>,
}

impl PreparedArchives {
    /// Removes temporary archive copies after the linker has consumed the plan.
    pub(super) fn cleanup(self) {
        if let Some(scratch) = self.scratch {
            let _ = std::fs::remove_dir_all(scratch);
        }
    }
}

/// Whether the target links through Apple ld64 (macOS and the iOS device and simulator
/// variants, which all report `Platform::MacOS`), the only linker that needs this surgery:
/// GNU ld and lld already run with `--allow-multiple-definition` when bridges stack.
pub(super) fn applies_to(target: crate::codegen_support::platform::Target) -> bool {
    target.platform == crate::codegen_support::platform::Platform::MacOS
}

/// Prepares deduplicated copies when a plan force-loads two or more Rust bridges.
pub(super) fn prepare(plan: &LinkPlan) -> PreparedArchives {
    let whole_archives: Vec<PathBuf> = plan
        .items()
        .iter()
        .filter_map(|item| match item {
            LinkItem::StaticArchive {
                path,
                whole_archive: true,
                origin: LinkOrigin::Bridge { .. },
            } => Some(path.clone()),
            _ => None,
        })
        .collect();
    if whole_archives.len() < 2 {
        return PreparedArchives {
            plan: plan.clone(),
            scratch: None,
        };
    }

    // FAIL CLOSED: without a private scratch directory there is nowhere safe to write the
    // deduplicated copies, so the plan is returned unchanged and the link proceeds with the
    // original archives. Deduplication is an optimization; a predictable scratch path is not
    // an acceptable price for it.
    let Some(scratch) = create_private_scratch() else {
        return PreparedArchives {
            plan: plan.clone(),
            scratch: None,
        };
    };
    let mut provider_names = HashSet::default();
    let mut provider_symbols: HashMap<String, String> = HashMap::default();
    let mut replacements = HashMap::default();

    for (index, archive) in whole_archives.iter().enumerate() {
        if index == 0 {
            if let Some(names) = ar_members(archive) {
                provider_names.extend(names);
            }
            for (name, symbols) in nm_member_globals(archive) {
                let stem = crate_stem(&name);
                for symbol in symbols {
                    provider_symbols.insert(symbol, stem.clone());
                }
            }
        } else if let Some(stripped) = dedup_macos_archive(
            archive,
            &mut provider_names,
            &mut provider_symbols,
            &scratch,
        ) {
            replacements.insert(archive.clone(), stripped);
        }
    }

    let items = plan
        .items()
        .iter()
        .cloned()
        .map(|item| replace_archive(item, &replacements))
        .collect();
    PreparedArchives {
        plan: LinkPlan::from_items(items),
        scratch: Some(scratch),
    }
}

/// Replaces one whole bridge archive path while preserving all typed metadata.
fn replace_archive(item: LinkItem, replacements: &HashMap<PathBuf, PathBuf>) -> LinkItem {
    match item {
        LinkItem::StaticArchive {
            path,
            whole_archive,
            origin,
        } => LinkItem::StaticArchive {
            path: replacements.get(&path).cloned().unwrap_or(path),
            whole_archive,
            origin,
        },
        other => other,
    }
}

/// Creates an unpredictable, owner-only scratch directory for the deduplicated copies.
///
/// `mkdtemp(3)` in one step: the name carries six characters of kernel-chosen randomness, the
/// directory is created EXCLUSIVELY (so an attacker-planted directory cannot be adopted), and
/// the mode is `0700` from the moment it exists, with no window between creation and
/// permission fixup.
///
/// The path used to be `<tmp>/elephc-link-dedup-<pid>`, created with `create_dir_all` — which
/// SUCCEEDS on a directory that already exists. On a multi-user machine another local user
/// could predict or race the compiler's pid, pre-create that directory with permissive
/// access, and plant a symlink named after a bridge archive; the copy would then truncate and
/// overwrite the symlink's target with the compiler user's permissions (issue #889).
fn create_private_scratch() -> Option<PathBuf> {
    use std::ffi::{CString, OsStr};
    use std::os::unix::ffi::OsStrExt;

    let mut template = std::env::temp_dir();
    template.push("elephc-link-dedup-XXXXXX");
    let template = CString::new(template.as_os_str().as_bytes()).ok()?;
    let mut buffer = template.into_bytes_with_nul();
    // SAFETY: `buffer` is a NUL-terminated, writable C string ending in the six `X`
    // characters `mkdtemp` requires; it stays alive and unaliased for the call, and
    // `mkdtemp` only rewrites those six bytes in place.
    let created = unsafe { libc::mkdtemp(buffer.as_mut_ptr() as *mut libc::c_char) };
    if created.is_null() {
        return None;
    }
    let path_bytes = &buffer[..buffer.len() - 1];
    Some(PathBuf::from(OsStr::from_bytes(path_bytes)))
}

/// Lists object member names in an archive through `ar t`.
fn ar_members(archive: &Path) -> Option<Vec<String>> {
    let output = Command::new("ar").arg("t").arg(archive).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(|line| line.trim().to_string())
            .filter(|line| {
                !line.is_empty() && line != "__.SYMDEF" && line != "__.SYMDEF SORTED"
            })
            .collect(),
    )
}

/// Parses the readable member headers and global symbols emitted by macOS `nm -gU`.
fn nm_member_globals(archive: &Path) -> Vec<(String, Vec<String>)> {
    let Ok(output) = Command::new("nm").args(["-gU"]).arg(archive).output() else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut members: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        if line.ends_with(':') && !line.contains(char::is_whitespace) {
            let inner = &line[..line.len() - 1];
            let name = match inner.rfind('(') {
                Some(open) => inner[open + 1..]
                    .strip_suffix(')')
                    .unwrap_or(&inner[open + 1..]),
                None => inner,
            };
            members.push((name.to_string(), Vec::new()));
            continue;
        }
        if let Some(symbol) = line.split_whitespace().last() {
            if let Some(last) = members.last_mut() {
                last.1.push(symbol.to_string());
            }
        }
    }
    members
}

/// Copies an archive and removes members already provided by earlier whole archives.
fn dedup_macos_archive(
    archive: &Path,
    provider_names: &mut HashSet<String>,
    provider_symbols: &mut HashMap<String, String>,
    scratch: &Path,
) -> Option<PathBuf> {
    let names = ar_members(archive)?;
    let per_member = nm_member_globals(archive);
    let readable: HashMap<&str, &Vec<String>> = per_member
        .iter()
        .map(|(name, symbols)| (name.as_str(), symbols))
        .collect();
    let mut strip = HashSet::default();
    for name in &names {
        let duplicate_name = provider_names.contains(name);
        let duplicate_symbols = readable
            .get(name.as_str())
            .map(|symbols| {
                !symbols.is_empty()
                    && symbols
                        .iter()
                        .all(|symbol| provider_symbols.contains_key(symbol))
            })
            .unwrap_or(false);
        if duplicate_name || duplicate_symbols {
            strip.insert(name.clone());
        }
    }
    // Members that survive but still redefine C-ABI symbols an earlier archive provides: two
    // Rust staticlibs embed their own copy of a shared crate, compiled under different crate
    // hashes, so the mangled symbols differ but its `#[no_mangle]` exports collide.
    let mut localize: Vec<(String, Vec<String>)> = Vec::new();
    for name in &names {
        if strip.contains(name) {
            continue;
        }
        let Some(symbols) = readable.get(name.as_str()) else {
            continue;
        };
        let stem = crate_stem(name);
        let mut colliding = Vec::new();
        for symbol in symbols.iter().filter(|symbol| is_c_abi_symbol(symbol)) {
            if let Some(owner) = provider_symbols.get(symbol) {
                if *owner != stem {
                    // A collision between different crates is a real conflict: keep the
                    // original archive so the linker reports it instead of hiding a symbol.
                    eprintln!(
                        "warning: {} member {name} redefines `{symbol}` from crate `{owner}`; \
                         not deduplicating this archive",
                        archive.display()
                    );
                    return None;
                }
                colliding.push(symbol.clone());
            }
        }
        if !colliding.is_empty() {
            localize.push((name.clone(), colliding));
        }
    }
    if strip.is_empty() && localize.is_empty() {
        return None;
    }

    for name in &names {
        if !strip.contains(name) {
            provider_names.insert(name.clone());
            if let Some(symbols) = readable.get(name.as_str()) {
                let stem = crate_stem(name);
                let hidden: HashSet<&String> = localize
                    .iter()
                    .filter(|(member, _)| member == name)
                    .flat_map(|(_, symbols)| symbols.iter())
                    .collect();
                for symbol in *symbols {
                    if !hidden.contains(symbol) {
                        provider_symbols
                            .entry(symbol.clone())
                            .or_insert_with(|| stem.clone());
                    }
                }
            }
        }
    }

    let copy = scratch.join(archive.file_name()?);
    // `create_new` is `O_CREAT | O_EXCL`, which refuses to follow a symlink and fails
    // outright if anything already sits at the destination — unlike `fs::copy`, which
    // happily truncates whatever a symlink points at. The private scratch directory already
    // makes a pre-placed symlink unreachable; this is the second lock on the same door.
    //
    // `io::copy` rather than `fs::read` + `write_all`: a whole-archived bridge can be tens
    // of megabytes and several are deduplicated in one link, so reading each one entirely
    // into memory first would add a spike proportional to the archive set for no reason.
    // The streaming copy is what `fs::copy` would do, minus the symlink-following open.
    let mut source = std::fs::File::open(archive).ok()?;
    let mut destination = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&copy)
        .ok()?;
    std::io::copy(&mut source, &mut destination).ok()?;
    drop(destination);
    let strip: Vec<&String> = strip.iter().collect();
    for chunk in strip.chunks(256) {
        let success = Command::new("ar")
            .arg("d")
            .arg(&copy)
            .args(chunk.iter().map(|member| member.as_str()))
            .status()
            .ok()?
            .success();
        if !success {
            return None;
        }
    }
    for (member, symbols) in &localize {
        if !localize_member_symbols(&copy, member, symbols, scratch) {
            return None;
        }
    }
    if !Command::new("ranlib")
        .arg(&copy)
        .status()
        .ok()?
        .success()
    {
        return None;
    }
    Some(copy)
}

/// Returns the crate name an object member belongs to (`crate-<hash>.<cgu>.rcgu.o` -> `crate`).
fn crate_stem(member: &str) -> String {
    member
        .split(['-', '.'])
        .next()
        .unwrap_or(member)
        .to_string()
}

/// Whether a global is a C-ABI export (`#[no_mangle]`) rather than a hash-qualified Rust symbol.
fn is_c_abi_symbol(symbol: &str) -> bool {
    symbol.starts_with('_')
        && !symbol.starts_with("__R")
        && !symbol.starts_with("__ZN")
        && !symbol.starts_with("_anon.")
}

/// Rewrites one archive member so the given globals become local to it, then puts it back.
///
/// `ld -r` turns an unexported symbol into a local one, so the member keeps resolving its own
/// references while other members bind the earlier archive's definition.
fn localize_member_symbols(archive: &Path, member: &str, symbols: &[String], scratch: &Path) -> bool {
    let dir = scratch.join(format!("localize-{}", crate_stem(member)));
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let extracted = Command::new("ar")
        .arg("x")
        .arg(archive)
        .arg(member)
        .current_dir(&dir)
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if !extracted {
        return false;
    }
    let input = dir.join(member);
    let output = dir.join(format!("localized-{member}"));
    let mut command = Command::new("ld");
    command.args(["-r", "-arch", "arm64"]);
    for symbol in symbols {
        command.arg("-unexported_symbol").arg(symbol);
    }
    command.arg(&input).arg("-o").arg(&output);
    if !command.status().map(|status| status.success()).unwrap_or(false) {
        return false;
    }
    if std::fs::rename(&output, &input).is_err() {
        return false;
    }
    let replaced = Command::new("ar")
        .arg("d")
        .arg(archive)
        .arg(member)
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
        && Command::new("ar")
            .arg("r")
            .arg(archive)
            .arg(&input)
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
    let _ = std::fs::remove_dir_all(&dir);
    replaced
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every Apple target (macOS, iOS device, iOS simulator) is deduplicated; Linux is not.
    #[test]
    fn dedup_applies_to_every_apple_target_and_no_linux_target() {
        use crate::codegen_support::platform::Target;
        for (name, expected) in [
            ("macos-aarch64", true),
            ("ios-arm64", true),
            ("ios-sim-arm64", true),
            ("linux-aarch64", false),
            ("linux-x86_64", false),
        ] {
            assert_eq!(applies_to(Target::parse(name).unwrap()), expected, "{name}");
        }
    }

    /// Issue #889: the scratch directory is unpredictable, owner-only, and freshly created.
    ///
    /// The old path was `<tmp>/elephc-link-dedup-<pid>` created with `create_dir_all`, which
    /// succeeds on a directory that already exists — so another local user could pre-create
    /// it with permissive access and plant symlinks inside.
    #[test]
    fn scratch_is_unpredictable_private_and_fresh() {
        use std::os::unix::fs::PermissionsExt;

        let first = create_private_scratch().expect("scratch must be creatable");
        let second = create_private_scratch().expect("scratch must be creatable");

        assert_ne!(first, second, "two scratch paths must not collide");
        assert!(
            !first.to_string_lossy().contains(&std::process::id().to_string()),
            "the name must not be derived from the pid: {first:?}"
        );

        for path in [&first, &second] {
            let metadata = std::fs::metadata(path).expect("scratch must exist");
            assert!(metadata.is_dir());
            assert_eq!(
                metadata.permissions().mode() & 0o777,
                0o700,
                "scratch must be owner-only: {path:?}"
            );
            assert_eq!(
                std::fs::read_dir(path).expect("scratch must be readable").count(),
                0,
                "scratch must be fresh and empty: {path:?}"
            );
        }

        let _ = std::fs::remove_dir_all(&first);
        let _ = std::fs::remove_dir_all(&second);
    }

    /// A destination that already exists — a planted symlink among them — is REFUSED rather
    /// than followed and truncated.
    #[test]
    fn an_existing_destination_is_refused_not_followed() {
        let scratch = create_private_scratch().expect("scratch must be creatable");
        let victim = scratch.join("victim.txt");
        std::fs::write(&victim, b"original").expect("victim must be writable");

        let planted = scratch.join("libbridge.a");
        std::os::unix::fs::symlink(&victim, &planted).expect("symlink must be creatable");

        let opened = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&planted);
        assert!(
            opened.is_err(),
            "create_new must refuse a pre-existing destination"
        );
        assert_eq!(
            std::fs::read(&victim).expect("victim must still be readable"),
            b"original",
            "the symlink target must be untouched"
        );

        let _ = std::fs::remove_dir_all(&scratch);
    }

    /// Two Rust-style archives embedding the same crate under different hashes collide on its
    /// `#[no_mangle]` exports; the deduplicated copy of the later one must link beside the first.
    #[cfg(target_os = "macos")]
    #[test]
    fn hash_split_crate_members_link_after_deduplication() {
        let dir = create_private_scratch().expect("scratch must be creatable");
        let write = |name: &str, body: &str| {
            let path = dir.join(name);
            std::fs::write(&path, body).unwrap();
            path
        };
        let compile = |source: &Path, object: &str| {
            let out = dir.join(object);
            let status = Command::new("clang")
                .args(["-arch", "arm64", "-c"])
                .arg(source)
                .arg("-o")
                .arg(&out)
                .status()
                .expect("clang must run");
            assert!(status.success());
            out
        };
        // Same crate stem, different hash: a shared C export plus a hash-qualified helper.
        let first = compile(
            &write("a.c", "int shared_export(void){return 7;} int _RNvAAAhelper(void){return 1;}"),
            "shared_crate-1111.cgu.rcgu.o",
        );
        let second = compile(
            &write("b.c", "int shared_export(void){return 7;} int _RNvBBBhelper(void){return 2;}"),
            "shared_crate-2222.cgu.rcgu.o",
        );
        let user = compile(
            &write("u.c", "extern int shared_export(void); extern int _RNvBBBhelper(void); int second_user(void){return shared_export()+_RNvBBBhelper();}"),
            "second_user-3333.cgu.rcgu.o",
        );
        let main = compile(
            &write("m.c", "extern int second_user(void); int main(void){return second_user()==9?0:1;}"),
            "main.o",
        );
        let archive = |name: &str, members: &[&Path]| {
            let path = dir.join(name);
            let status = Command::new("ar").arg("rcs").arg(&path).args(members).status().unwrap();
            assert!(status.success());
            path
        };
        let lib_a = archive("libfirst.a", &[&first]);
        let lib_b = archive("libsecond.a", &[&second, &user]);
        let bridge = |path: &Path, name: &str| LinkItem::StaticArchive {
            path: path.to_path_buf(),
            whole_archive: true,
            origin: LinkOrigin::Bridge { name: name.to_string() },
        };
        let plan = LinkPlan::from_items(vec![bridge(&lib_a, "first"), bridge(&lib_b, "second")]);
        let link = |a: &Path, b: &Path| {
            Command::new("clang")
                .args(["-arch", "arm64", "-Wl,-force_load"])
                .arg(format!("-Wl,{}", a.display()))
                .arg("-Wl,-force_load")
                .arg(format!("-Wl,{}", b.display()))
                .arg(&main)
                .arg("-o")
                .arg(dir.join("probe"))
                .output()
                .unwrap()
        };
        assert!(!link(&lib_a, &lib_b).status.success(), "fixture must collide without dedup");
        let prepared = prepare(&plan);
        let replaced: Vec<PathBuf> = prepared
            .plan
            .items()
            .iter()
            .filter_map(|item| match item {
                LinkItem::StaticArchive { path, .. } => Some(path.clone()),
                _ => None,
            })
            .collect();
        let output = link(&replaced[0], &replaced[1]);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(Command::new(dir.join("probe")).status().unwrap().success());
        prepared.cleanup();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
