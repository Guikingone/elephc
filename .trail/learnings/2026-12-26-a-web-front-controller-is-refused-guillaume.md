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

## Tried and ruled out
Reading the worker's exit code: 255 with no text says nothing, the refused include wrote its message to an output that was then dropped.

## Watch out
`emit_load_symbol_to_reg` clobbers x9 on aarch64: a route kept in x9 across it sent CLI memory fatals to stderr.
