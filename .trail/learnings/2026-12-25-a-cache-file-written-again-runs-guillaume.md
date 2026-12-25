---
title: "A cache file written again runs the compiled code: values are handed over, a declaring file's location is bound"
author: Guillaume
date: 2026-12-25
branch: m5-request-cost
id: l-48aacbf4
scope: repo
status: active
src: agent
touches:
  - src/include_templates.rs
  - src/include_relocation.rs
  - src/include_twins.rs
  - examples/symfony-app/README.md
  - src/codegen/source_units/compiled_include.rs
  - tests/no_interpreter_tests.rs
---

## Decided
A program without the interpreter answers a rewritten cache file from the bytes it compiled. A file whose scalar literals changed runs a second copy of the unit taking them as arguments, only for files a `[build] include` entry names. A file declaring a class cannot be copied, so its `__DIR__` / `__FILE__` read a per-unit PHP static bound when the same bytes are included from another path, and only while the class is not declared.
Without the interpreter, `include` / `include_once` of a rewritten file the binary holds no code for raises an E_WARNING at the include's line (handler, `@` and error_reporting apply) and answers false, and the include_once record is left unmarked. `require` keeps failing. Applies to twinned, templated and data files alike.

## Tried and ruled out
Holes inside class or function bodies: a second class of the same name cannot be declared. Handing the matched values to the variant through a runtime-owned box: a throw inside the variant stranded it, so the PHP dispatch function unserializes the reader's text itself.
A fatal for both: Symfony's file cache pools write entries at run time and take a failed include as a miss, so the second run of a command died on an entry the first had written.

## Watch out
A computed include can stay a statement after the resolver (`require $base . '/x';`), not only the internal call: a scan for "does the program include at run time" must count both. A constant position (`const`, property default) using `__DIR__` keeps the file at its compiled path.

In the code: src/include_templates.rs, src/include_relocation.rs, src/include_twins.rs
The warning says the content was not compiled into the program. Do not reword it as a permission or missing-file error.

In the code: src/codegen/source_units/compiled_include.rs
