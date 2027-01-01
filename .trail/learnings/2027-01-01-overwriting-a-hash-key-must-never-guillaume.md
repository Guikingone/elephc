---
title: Overwriting a hash key must never rebuild the table
author: Guillaume
date: 2027-01-01
branch: wip/m5-arrays
id: l-1ef2dcc2
scope: repo
status: active
src: agent
touches:
  - crates/elephc-builtin-contract/src/html_entities.rs
  - docs/internals/the-runtime.md
  - src/bcmath_prelude/operators.rs
  - src/codegen/lower_inst/builtins/strings/replace_wrap.rs
  - src/codegen/lower_inst/objects/mixed_property_type_guard/outlined.rs
  - src/codegen_support/runtime/arrays/hash_layout/native_growth.c
  - src/codegen_support/runtime/arrays/hash_set.rs
  - src/htmlspecialchars_prelude.rs
  - src/http_build_query_prelude.rs
  - src/ir_lower/expr/call_arg_coercion.rs
---

## Decided
The runtime hash write looks the key up first and grows only when it is about to insert. A walk's cursor is a slot number, so a rebuild during an overwrite sends it to other entries: lost values, zeros, TypeErrors or an endless loop, different on each run. Unpacking into a float or string variadic through an interface hit it, because that walk clears each entry it has consumed in the same table.

In the code: `__rt_hash_set` in src/codegen_support/runtime/arrays/hash_set.rs, both architectures; the writer is `clear_consumed_argument` in src/ir_lower/expr/enum_method_args.rs.

## Tried and ruled out
- Enlarging literal hashes again: the old fixed capacity of 16 only hid the defect for small arrays; the exact capacities exposed it.
- Stopping the walk from clearing entries: it needs to, so that the named leftovers are known, and any other walk would keep the same trap.

## Watch out
- A walk that inserts new keys into the table it reads is not protected: an insertion may still rebuild it.
