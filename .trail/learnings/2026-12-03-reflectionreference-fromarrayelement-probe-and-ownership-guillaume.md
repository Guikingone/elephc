---
title: "ReflectionReference::fromArrayElement probe and ownership"
author: Guillaume
date: 2026-12-03
branch: deepclone-e2e
cost: { minutes: 509, tokens: 1064610 }
touches:
  - crates/elephc-builtin-contract/src/catalog_data.rs
  - docs/php/classes.md
  - scripts/docs/builtin_registry.json
  - src/builtins/system/mod.rs
  - src/codegen/lower_inst/builtins.rs
  - src/codegen/lower_inst/runtime_functions/group_09.rs
  - src/codegen_support/runtime/arrays/mod.rs
  - src/codegen_support/runtime/emitters/managed.rs
  - src/ir/runtime_fn.rs
  - src/ir_lower/expr/static_method_calls.rs
---

## Decided
ReflectionReference::fromArrayElement is an AST body over the internal builtin __elephc_array_element_ref_cell (probe in array_element_ref_probe.rs, both arches). It returns -1 absent, 0 plain or single-owner, else the cell address; the id repeats the 8 address bytes to 20 bytes (no sha1: it links the crypto bridge). The object owns a share through a private __hold array built by a private static helper. Self-referential arrays are the one single-owner reference php keeps.

## Tried and ruled out
A typed array parameter on the builtin class copies the hash on entry, so every marker looks shared and every reference reads live; the parameter is untyped with an is_array guard. A hold written inline in fromArrayElement had the same effect. Branching between global labels with a conditional branch fails to assemble; a global entry that falls through into the next global label is dead-stripped to padding (SIGILL): stubs set a flag and b to one core.

## Watch out
(array) of an object with a DECLARED reference-bound property yields a plain entry in elephc (php keeps the reference): repro .elephc-work/dc/repro/k1_cast_declared_ref.php. Float keys are rejected by the checker for int|string. The runtime cache key now covers the boxed-throwable-message flag.
