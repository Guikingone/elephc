//! Purpose:
//! End-to-end tests for the `sqlite3` extension surface (`SQLite3`, `SQLite3Stmt`,
//! `SQLite3Result`) built over the PDO SQLite driver.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected outputs are the stdout of `php -n` on the same program (PHP 8.5), including the
//!   restart-after-exhaustion `fetchArray()` and the `SQLite3Exception` path.

use crate::support::*;

/// A program exercising open/exec/query/prepare/bind/fetch/escape/error paths prints exactly what
/// php's sqlite3 extension prints, and `extension_loaded('sqlite3')` is true for it.
#[test]
fn test_sqlite3_surface_matches_php() {
    let out = compile_and_run(
        r#"<?php
$db = new SQLite3(':memory:');
var_dump(extension_loaded('sqlite3'));
var_dump($db->exec('CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT, score REAL)'));
var_dump($db->exec("INSERT INTO t (name, score) VALUES ('ada', 1.5), ('bob', 2)"));
echo $db->lastInsertRowID(), ' ', $db->changes(), "\n";
$r = $db->query('SELECT id, name, score FROM t ORDER BY id');
echo $r->numColumns(), $r->columnName(1), "\n";
while ($row = $r->fetchArray(SQLITE3_ASSOC)) { echo json_encode($row), "\n"; }
var_dump($r->fetchArray());
$s = $db->prepare('SELECT name FROM t WHERE id = :id');
$s->bindValue(':id', 2, SQLITE3_INTEGER);
$res = $s->execute();
print_r($res->fetchArray(SQLITE3_NUM));
$s2 = $db->prepare('INSERT INTO t (name, score) VALUES (?, ?)');
$s2->bindValue(1, "it's");
$s2->bindValue(2, 3.25, SQLITE3_FLOAT);
$s2->execute();
echo $db->changes(), ' ', $db->lastInsertRowID(), "\n";
var_dump($db->querySingle('SELECT name FROM t WHERE id = 3'));
var_dump($db->querySingle('SELECT * FROM t WHERE id = 1', true));
var_dump($db->querySingle('SELECT name FROM t WHERE id = 99'));
echo SQLite3::escapeString("a'b"), "\n";
print_r($db->query('SELECT 1 AS a, 2 AS b')->fetchArray());
echo $db->lastErrorCode(), $db->lastErrorMsg(), "\n";
var_dump($db->enableExceptions(true));
try { $db->exec('SELEC'); } catch (Exception $e) { echo get_class($e), ': ', $e->getMessage(), '|', $e->getCode(), "\n"; }
echo $db->lastErrorMsg(), "\n";
var_dump(SQLite3::version()['versionString'] === (new PDO('sqlite::memory:'))->query('select sqlite_version()')->fetchColumn());
var_dump($db->close());
"#,
    );
    assert_eq!(
        out,
        r#"bool(true)
bool(true)
bool(true)
2 2
3name
{"id":1,"name":"ada","score":1.5}
{"id":2,"name":"bob","score":2}
array(6) {
  [0]=>
  int(1)
  ["id"]=>
  int(1)
  [1]=>
  string(3) "ada"
  ["name"]=>
  string(3) "ada"
  [2]=>
  float(1.5)
  ["score"]=>
  float(1.5)
}
Array
(
    [0] => bob
)
1 3
string(4) "it's"
array(3) {
  ["id"]=>
  int(1)
  ["name"]=>
  string(3) "ada"
  ["score"]=>
  float(1.5)
}
NULL
a''b
Array
(
    [0] => 1
    [a] => 1
    [1] => 2
    [b] => 2
)
0not an error
bool(false)
SQLite3Exception: near "SELEC": syntax error|1
near "SELEC": syntax error
bool(true)
bool(true)
"#
    );
}

/// The literal `extension_loaded('sqlite3')` probe alone (the Symfony Demo's requirement check)
/// is enough to carry the extension, and the constants hold php's values.
#[test]
fn test_sqlite3_extension_probe_and_constants() {
    let out = compile_and_run(
        r#"<?php
var_dump(extension_loaded('sqlite3'), extension_loaded('SQLITE3'));
echo SQLITE3_ASSOC, SQLITE3_NUM, SQLITE3_BOTH, SQLITE3_INTEGER, SQLITE3_FLOAT, SQLITE3_TEXT, SQLITE3_BLOB, SQLITE3_NULL, SQLITE3_OPEN_READONLY, SQLITE3_OPEN_READWRITE, SQLITE3_OPEN_CREATE, "\n";
"#,
    );
    assert_eq!(out, "bool(true)\nbool(true)\n12312345124\n");
}
