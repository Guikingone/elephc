//! Purpose:
//! A class named only by a string inside a callable (`['Fqcn', 'm']`, `'Fqcn::m'`) is autoloaded.
//!
//! Called from:
//! - The codegen integration harness on every executable supported target.
//!
//! Key details:
//! - The casters are never named by `::class`, `new` or a type: Symfony's
//!   `AbstractCloner::$defaultCasters` lists them as strings, and php autoloads them on the call.
//! - Uses the production CLI and resolver, and removes the fixture even after assertion failures.

use crate::support::*;
use std::path::PathBuf;

/// Owns the Composer fixture until compilation and execution assertions finish.
struct CallableStringProject(PathBuf);

impl Drop for CallableStringProject {
    /// Removes only this test's project on success and unwinding.
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Literal callable arrays and `'Fqcn::m'` strings in a property default pull their class in, so
/// `call_user_func()` and `$cb(...)` find it exactly as php's autoloader would.
#[test]
fn test_callable_string_class_is_autoloaded_and_called() {
    let project = CallableStringProject(make_cli_test_dir("elephc_callable_string_autoload"));
    let dir = &project.0;
    fs::create_dir(dir.join("src")).unwrap();
    // The casters live in a vendor package: only a package class reached by a reference joins the
    // build (the root project's own classes are all compiled).
    fs::create_dir_all(dir.join("vendor/acme/pkg/src")).unwrap();
    fs::write(dir.join("vendor/acme/pkg/composer.json"),
        r#"{"name":"acme/pkg","autoload":{"psr-4":{"Acme\\":"src/"}}}"#).unwrap();
    fs::write(dir.join("composer.json"), r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#).unwrap();
    fs::write(dir.join("vendor/acme/pkg/src/Casters.php"), r#"<?php
namespace Acme;
final class Casters {
    public static function stub(string $v, int $n): string { return "stub:$v:$n"; }
    public static function other(string $v): string { return "other:$v"; }
}
"#).unwrap();
    fs::write(dir.join("src/Cloner.php"), r#"<?php
namespace App;
class Cloner {
    public static array $defaultCasters = [
        'first' => ['Acme\Casters', 'stub'],
        'second' => 'Acme\Casters::other',
    ];
    public function run(string $key, mixed ...$args): string {
        $cb = static::$defaultCasters[$key];
        return $key === 'first' ? \call_user_func($cb, ...$args) : $cb(...$args);
    }
}
"#).unwrap();
    fs::write(dir.join("main.php"), r#"<?php
$c = new App\Cloner();
echo $c->run('first', 'a', 3), '|', $c->run('second', 'b'), "\n";
"#).unwrap();
    let compiled = elephc_cli_command(dir)
        .args(["--target", target().as_str(), "main.php"])
        .output()
        .expect("run compiler");
    assert!(compiled.status.success(), "compilation failed: {}",
        String::from_utf8_lossy(&compiled.stderr));
    let output = run_binary_with_args(&dir.join("main"), dir, &[]);
    assert!(output.status.success(), "execution failed: {}",
        String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "stub:a:3|other:b\n");
}
