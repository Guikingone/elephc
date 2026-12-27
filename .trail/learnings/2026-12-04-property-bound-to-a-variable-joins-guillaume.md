---
title: "Property bound to a variable joins the variable's reference; cast entries read as live references"
author: Guillaume
date: 2026-12-04
branch: deepclone-e2e
touches:
  - docs/php/functions.md
  - src/codegen_support/runtime/arrays/array_element_ref_probe.rs
  - src/codegen_support/runtime/io/var_dump_walk.rs
  - src/ir_lower/context.rs
  - src/ir_lower/expr/mod.rs
  - src/ir_lower/stmt/mod.rs
  - tests/codegen/mod.rs
  - tests/codegen/deepclone_property_references.rs
---

## Decided
- `$o->p = &$local` is parsed as Synthetic [PropertyAssign(o,p,$local), RefAssign{$local, o->p}]: the local adopted the property's NEW cell and dropped its earlier sharers (`$t->x = &$v; $t->y = &$v; $t->x = 9` gave 7|7). `bind_property_to_local_cell` (ir_lower/context.rs), matched in stmt/mod.rs next to the by-ref-param arm, now binds the property to the cell the local already is: hash route for stdClass/dynamic (reuses lower_dynamic_property_assign with an ArrayReference source), slot route (AcquireRefCell + BindPropRefCell) for declared slots that own a reference cell.
- `(array) $o` already projected a shared Mixed wrapper (object_vars.rs, identity word 1); only the consumers did not recognise it. `__rt_array_element_ref_probe` and var_dump's mixed value renderer now treat a nested Mixed box with identity 1 and more than one PHP-visible owner as a live reference (both arches).

## Tried and ruled out
- A new cast-time marker walker in export_props/object_to_array (tag-13 markers per cast entry): writes passed through but ReflectionReference/var_dump stayed blind, and it added a call per declared row. Reverted; fixing the consumers was the smaller change.

## Watch out
- Declared slots whose type was inferred from a default (`public $d = 1` becomes int) hold concrete-payload cells; the local's cell is not the property's payload type, so the new route returns false and the legacy copy path runs (silent 7|7). Needs untyped-with-default properties promoted as Mixed (fabricated-types family).
- test_a_closure_capture_by_reference_of_an_unset_local in deepclone_shapes fails (NULL instead of array) with and without this change.
- Runtime-named binds into declared slots (r2/r5), receivers typed `object` (c21), `$s->b = &$s->a` and `$o->a = &$arr['x']` on stdClass are not handled by this commit.
