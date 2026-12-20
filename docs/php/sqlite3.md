---
title: "SQLite3"
description: "The sqlite3 extension surface: SQLite3, SQLite3Stmt, SQLite3Result, SQLite3Exception and the SQLITE3_* constants, built over the PDO SQLite driver."
sidebar:
  order: 19
---

elephc provides php's `sqlite3` extension classes on top of the PDO SQLite driver the
compiler already links, so a program that uses `SQLite3`, or probes
`extension_loaded('sqlite3')` (Symfony Demo's requirement check does), carries the surface and
`extension_loaded('sqlite3')` answers `true` for it.

```php
$db = new SQLite3(':memory:');
$db->exec('CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT)');
$stmt = $db->prepare('INSERT INTO t (name) VALUES (:n)');
$stmt->bindValue(':n', 'ada', SQLITE3_TEXT);
$stmt->execute();
$result = $db->query('SELECT * FROM t');
while ($row = $result->fetchArray(SQLITE3_ASSOC)) { print_r($row); }
```

Supported: `open`, `close`, `exec`, `query`, `querySingle`, `prepare`, `lastInsertRowID`, `changes`,
`lastErrorCode`, `lastErrorMsg`, `busyTimeout`, `enableExceptions`, `escapeString`, `version`;
`SQLite3Stmt::bindValue`, `bindParam` (by value), `clear`, `reset`, `execute`, `getSQL`;
`SQLite3Result::fetchArray`, `numColumns`, `columnName`, `reset`, `finalize`.

Differences from php: a failure without `enableExceptions(true)` raises an `E_USER_WARNING`
(php raises `E_WARNING`) with php's `SQLite3::method(): message` text; user-defined functions,
collations, blobs streams, backup and `loadExtension` are not provided; `SQLite3Stmt::bindParam`
binds the value at call time; `columnType`, `paramCount` are absent and the open `$flags` and
`$encryptionKey` arguments are accepted but not applied.
