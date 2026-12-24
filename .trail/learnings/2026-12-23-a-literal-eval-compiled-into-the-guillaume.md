---
title: A literal eval compiled into the program changes what eval-boundary tests exercise
author: Guillaume
date: 2026-12-23
branch: m5-integ-fix
id: l-0c6d4fd9
scope: repo
status: active
src: agent
touches:
  - crates/elephc-magician/src/interpreter/tests/operand_ownership.rs
  - tests/codegen/globals_dynamic.rs
  - tests/codegen/objects/mixed_magic_hash.rs
  - tests/codegen/simplexml/review_type_boundaries.rs
  - tests/codegen/sodium.rs
  - tests/codegen/support/compiler.rs
  - src/literal_eval_inline.rs
---

## Decided
Fixtures that test behaviour on the eval boundary opt into the interpreter with the harness's with_eval() guard; their assertions stay as php prints them.

## Tried and ruled out
Adapting expectations to the default build. A default build splices a literal eval into the program, so types, handler ownership and refusals differ from what the fixture was written to check.

## Watch out
The gmp fixtures skip silently without the managed native library, so a green run does not show they ran.

In the code: tests/codegen/support/compiler.rs (assert_needs_eval_opt_in), src/literal_eval_inline.rs.
