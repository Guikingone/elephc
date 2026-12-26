---
title: A web front controller is refused when an autoloaded file declares an unguarded function
author: Guillaume
date: 2026-12-26
branch: m5-candidate
id: l-7063560b
scope: repo
status: active
src: agent
touches:
  - ".config/nextest.toml"
  - ".github/actions/build-release-artifacts/action.yml"
  - ".github/workflows/ci-build-host.yml"
  - ".github/workflows/ci-build-ios.yml"
  - ".github/workflows/ci.yml"
  - ".github/workflows/release.yml"
  - Cargo.lock
  - Cargo.toml
  - crates/elephc-builtin-contract/src/catalog_classes.rs
  - crates/elephc-builtin-contract/src/catalog_constants.rs
---

## Decided
The front controller's `return <closure>` is served by a compiled function only when everything before it can run twice. Function variant groups (which the resolver creates for every unguarded function of an included file, even a single one), native records and synthetic blocks holding only declarations now count as harmless. Every fatal of a `--web` handler is answered and written to the server's log.
In the code: `src/entry_return.rs`, `__elephc_web_application_fatal` rooted for every web build, `_rt_fatal_log`.
Every runtime helper that copies array values retains callable descriptors, as the clone helpers already did. The result owns its share of each closure; the reference count helper ignores static descriptors, so the check needs no other condition.
The master process calls libcurl's global initialization at startup, as php does when its curl module loads. Workers inherit it.
- A declared `array` result travels as a boxed cell; `iterable` alone is a raw heap pointer. So `iterable` on an interface method, an abstract method, or a method a descendant overrides is stored as `array|Traversable` (boxed), and the existing return adapters and ancestor adoption do the rest.
- A generator body always built a raw object. Its constructor now boxes it when the method's signature says the result is boxed.
- `$object::m()` is late bound like `$object->m()`: the object gives the class at run time.

## Tried and ruled out
Reading the worker's exit code: 255 with no text says nothing, the refused include wrote its message to an output that was then dropped.
Looking for the double free in the closure cleanup or in the property reset where it was reported. Both were correct: the missing reference came from the array union several calls earlier.
Turning off the macOS fork safety check, by environment or by a marker in the binary: a worker could then block on a lock that was held at the moment of the fork.
- Making the override return the raw pointer: a caller typed at the override then sees `iterable` where the source says `array`, and indexing the result is refused.

## Watch out
`emit_load_symbol_to_reg` clobbers x9 on aarch64: a route kept in x9 across it sent CLI memory fatals to stderr.
A closure has runtime tag 10, outside the 4 to 7 range the copy helpers tested for heap values, so it was silently copied as a scalar. A program only fails when the source array dies before the result. A double-free message has no file or line: replace the entry of the failure routine with a breakpoint instruction in a copy of the binary, sign it again, and read the stack in the macOS crash report.

In the code: src/codegen_support/runtime/arrays (hash_union, hash_reindex, array_replace and siblings), tests/codegen/runtime_gc/copied_closure_owners.rs.
The first workers never show the problem, because they are forked before the server has threads. Only a worker forked later, after a crash or a planned recycle, is killed, with signal 6 and an "objc ... when fork() was called" line.

In the code: emit_web_curl_startup in src/codegen/frame.rs, elephc_curl_startup in crates/elephc-curl/src/abi.rs, tests/codegen/curl/web_workers.rs.
- `iterable` stays raw for final uses that nothing overrides, so both forms exist: accept `iterable` wherever `array|Traversable` is accepted, and the reverse.
- An override of a static method that widens a declared parameter still gets an empty argument through `static::`.
In the code: `PhpType::php_iterable`, `build_method_sig`, `ancestor_return_storage`, `emit_generator_constructor`.
