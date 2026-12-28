---
title: "Splitting the main crate"
description: "Proposed decomposition of the `elephc` lib crate (src/, ~465k lines) into layered workspace crates."
sidebar:
  order: 30
---

## Why split

The `elephc` library crate (`src/`, 4313 files, ~465k lines) is a single crate because
its modules are densely interconnected. A dependency scan (`crate::X` references)
shows the hubs: `ir` (referenced by 1722 modules), `types` (1375), `codegen_support`
(1312), `builtins` (1116), `codegen` (840), `parser` (760), `errors` (542), `span` (435).
That density is real, not accidental — but it can still be layered. The goal is not a
clean DAG; it is **compile-time** improvement (today `cargo build` of the lib alone
exceeds several minutes) and clearer ownership, while keeping one binary.

## Size map (top-level modules of src/)

| Module | Lines | Files | Role |
|---|---|---|---|
| `codegen_support/` | 324 857 | 1093 | target/ABI/runtime-asm emission helpers (incl. 297k in `runtime/`) |
| `codegen/` | 225 595 | 541 | EIR → assembly backend (`lower_inst/` alone is 169k) |
| `ir_lower/` | 145 950 | 422 | AST → EIR lowering |
| `types/` | 121 522 | 278 | type checker / inference (106k in `checker/`) |
| `ir_passes/` | 57 833 | 182 | EIR passes |
| `optimize/` | 49 380 | 152 | IR optimization |
| `builtins/` | 40 580 | 1076 | builtin registry/semantics |
| `linker/` | 34 946 | 17 | linking, bridges, native packages |
| `monitor/` | 20 074 | 39 | APM/monitoring server |
| `ir/` | 16 610 | 31 | EIR data structures |
| preludes (`*_prelude`) | ~90k total | ~200 | injected PHP preludes per extension |
| `cli`, `pipeline`, `entry`, `api`, … | ~30k | ~60 | CLI + orchestration |

## Proposed layers (bottom → top)

1. **`elephc-core` (new)** — leaf foundations with no compiler deps:
   `span`, `source`, `errors`, `names`, `fast_hash`, `php_version`, `terminal_style`,
   `date_time_zone`. Today `parser`, `names`, `span`, `errors` already have ~no
   big-module deps; they just need to leave `src/`.

2. **`elephc-ir` (new)** — `ir/` (EIR structures) + `ir_passes/` + `optimize/`.
   Depends only on layer 1 + `types` traits it actually needs. `ir` is the most
   referenced module, so giving it a crate boundary is the highest-leverage move.

3. **`elephc-types` (new)** — `types/` checker/inference. Depends on `ir`, `errors`,
   `name_resolver`, `generics`.

4. **`elephc-frontend` (new)** — `parser` (chopper already exists as a crate for the
   lexer; the AST/parser part of `src/parser` stays here), `ir_lower/`, `resolver/`,
   `autoload/`, `name_resolver/`, preludes (`*_prelude`, `prelude_prune`,
   `synthetic_class`). Depends on 1–3 + `builtins`.

5. **`elephc-builtins` (new)** — `builtins/` registry + semantics. Depends on `ir`,
   `types`, `codegen_support` (for prelude emission).

6. **`elephc-codegen` (new)** — `codegen_support/` + `codegen/`. The biggest split;
   depends on `ir`, `builtins`, `types`. `codegen_support/runtime/` (297k of asm
   emission) could later become its own `elephc-runtime-emit` crate.

7. **`elephc-driver` (new, thin)** — `cli`, `pipeline`, `entry`, `api`, `linker`,
   `native_deps`, `phpext`, `monitor`, `doctor`, `opcache`, `repl`. This becomes the
   `elephc` binary's lib; everything above is a workspace dependency.

## Dependency direction (enforced by crate boundaries)

```
elephc-driver ─▶ elephc-codegen ─▶ elephc-builtins ─▶ elephc-ir ─▶ elephc-core
                  │                    │                  │
                  │                    ▼                  ▼
                  │               elephc-types ◀──── elephc-frontend
                  └──────────────▶ elephc-frontend
```

Note: the real graph is denser than this (e.g. `types` references `ir_lower`,
`codegen_support` references `types`), so the split must be done **incrementally**,
moving leaf-most modules first and turning the remaining `crate::` paths into
`elephc_x::` paths as each crate lands. Do not attempt a big-bang move.

## Suggested order of extraction (lowest risk first)

1. `span`, `source`, `errors`, `names`, `fast_hash`, `php_version` → `elephc-core`
2. `ir` (+ `ir_passes`, `optimize`) → `elephc-ir`
3. `types` → `elephc-types`
4. preludes + `prelude_prune` + `synthetic_class` → `elephc-preludes`
5. `builtins` → `elephc-builtins`
6. `codegen_support` + `codegen` → `elephc-codegen` (largest; do last, possibly in two steps)
7. remainder (`cli`/`pipeline`/`linker`/`monitor`/…) → `elephc-driver`

## What to keep in one crate for now

- `codegen_support/runtime/` (297k lines of target-specific asm emission) is internally
  cohesive and shares private emitter state; splitting it further only pays off once
  `elephc-codegen` exists as a crate.
- The 44 `crates/elephc-*` bridge crates are already separate and should stay as-is.

## Verification per step

After each extraction: `cargo check -p <new>`, `cargo test -p <new>`, then a full
`cargo build` + the repo's integration tests (`tests/`). The `include = [...]` list in
the root `Cargo.toml` must be updated so `cargo package` still ships `src/**` for
each moved crate (move the relevant glob to the new crate's manifest).
