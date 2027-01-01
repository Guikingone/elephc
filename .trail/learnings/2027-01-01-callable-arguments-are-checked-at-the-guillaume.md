---
title: "Callable arguments are checked at the call by one shared function, not inline and not from the trace"
author: Guillaume
date: 2027-01-01
branch: wip/m5-refusals
id: l-e24eb798
scope: repo
status: active
src: agent
touches:
  - crates/elephc-chopper/src/syntax/parser/control.rs
  - crates/elephc-chopper/src/syntax/parser/expr/prefix_complex.rs
  - crates/elephc-chopper/src/syntax/parser/stmt/mod.rs
  - scripts/php_text_parse_allowlist.json
  - src/backend_gap_prelude.rs
  - src/bcmath_prelude.rs
  - src/bcmath_prelude/operators.rs
  - src/builtins/array/array_unique.rs
  - src/builtins/array/key_sort.rs
  - src/codegen/lower_inst/builtins/io/resource_handles.rs
---

## Decided
- A `callable` argument is tested before the call so the TypeError can end with php's "called in FILE on line N". The test and the throw are functions shared by every call of the module; each site only calls them and passes its own line. In the code: `shared_param_checks.rs`.
- A nullable int or bool reference parameter keeps a boxed cell, but under `--strict-locals` the caller's variable is typed as declared after the call, so its non-null proof is lost as php requires.

## Tried and ruled out
- The test written inline at each call: 1340 assembly lines per site instead of 122, because `is_callable` and `str_contains` on a boxed value are long.
- Adding "called in" on entry to the callee from the backtrace: our trace gives a line to callbacks invoked by internal functions where php has none, so `array_map` callbacks would name a wrong call.

## Watch out
- `[class, method]` pairs and `Class::method` strings resolve in the callee's scope. The shared test leaves them to the entry check, whose message names no call site.
