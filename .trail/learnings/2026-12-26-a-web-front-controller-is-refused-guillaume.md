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
- A computed template include runs as a scoped closure. A template is refused only when it mentions a by-reference parameter or a name the caller reads after the include. Symfony's exception page reads a by-value parameter of the method that includes it, and refusing that left every error page without its template.
- An enum case keeps its written backing value, so a deprecated constant it reads is reported once, on the line it is written, when the enum is first used. `cases()` evaluates the cases only; `from()`, a case or a constant fetch evaluates the constants too.
- A local captured by reference is boxed from its first store. Unit tests that expected a raw string or int cell there described the older storage.
`$a[$k] = &$v` must replace whatever reference the element held, then drop the array's share of the old one. Writing the new marker into the old reference changed the variable behind it, in the original array too.
In the code: `__rt_hash_set_reference_boxed` in `src/codegen_support/runtime/arrays/hash_set.rs`; the same rule for persistent wrappers in `hash_set/persistent_references.rs` and `objects/mixed_array_set.rs`. Regression fixture: `tests/fixtures/php_parity/reference_bound_over_an_element_reference.php`.
A reference has one payload layout for all its holders. A typed property that is the only holder keeps its raw layout; one bound to a variable that another property also joins, that is bound in a loop, or that is a boxed by-reference parameter gets a boxed slot, and the parameter bound to it is boxed too, caller included (constructors as well).
In the code: `src/types/checker/shared_property_references.rs`, `ref_param_widening.rs`, `bind_property_to_local_cell` in `src/ir_lower/context.rs`.
- `exit()` and the uncaught report unwind to `{main}` through one routine. Inside a generator or a fiber it unwinds that body first, then the frames that resumed it, on the stack that is running.
- The coroutine gets an extra reference that is never given back: one of the resumer's locals may own it, and releasing it would unmap the running stack.
- The uncaught report prints the trace a Throwable recorded at creation when it has one. Only then can the abandoned locals be destroyed first, which is what lets an exception thrown by their destructors join the reported chain.
- A module that throws and has a destructor, a generator or a fiber records traces. The others keep the live walk and pay nothing.

In the code: `exceptions/main_activation.rs`, `exceptions/recorded_trace.rs`, `frame.rs::module_reports_from_recorded_traces`.
- The exception handler and shutdown functions are called by the engine: no call site (`[internal function]`) and a stack that starts at `{main}`. The abandoned frames are unwound before them.
- `exit()` and an uncaught exception call back into main's frame to destroy the script's variables in php's order: last declared first when nothing else owns them, then the remaining objects by handle. An `exit()` or a throw in one of those destructors stops the rest.
- A destructor call saves and restores the published call site, since nested objects are destroyed from the same place.
- Every non-static closure written in a method holds `$this`, even when its body does not read it: php reflects it and it keeps the object alive.

In the code: `emit_main_shutdown_order`, `emit_publish_engine_site`, `call_destructor.rs`, `ir_lower/expr/closures.rs`.
Symfony's file cache pools write objects as an anonymous class whose method returns a call on a literal, with the engine's int limit as expiry. A binary without the interpreter now reads those files: the exact text around the value and the function names come from the string literals of the compiled program, and compiled code makes the object, the call, the class constant or the enum case, because otherwise every stored object was a miss at each run, network requests included.
Files named by a build include entry are generated code: their computed includes are answered by the units, as those next to a preload script are, because a dev container has no preload script and the build refused 481 of its includes.

## Tried and ruled out
Reading the worker's exit code: 255 with no text says nothing, the refused include wrote its message to an output that was then dropped.
Looking for the double free in the closure cleanup or in the property reset where it was reported. Both were correct: the missing reference came from the array union several calls earlier.
Turning off the macOS fork safety check, by environment or by a marker in the binary: a worker could then block on a lock that was held at the moment of the fork.
- Making the override return the raw pointer: a caller typed at the override then sees `iterable` where the source says `array`, and indexing the result is refused.
- Counting every parameter as a name the caller reads: too strict, nobody reads a by-value parameter after the include.
Fixing only the persistent-wrapper paths changed nothing: an array literal's `&$v` element is a hash entry of its own reference kind (tag 11), not a wrapper.
Letting the variable adopt the property's cell: in a loop each turn moved the variable to a new object's cell, so earlier objects stopped sharing it.
- Walking the live frames after the unwinding: they are gone, and a generator's stack ended with its exception anyway.
- Rendering the report before the unwinding in every program: an exception thrown by a destructor then never appears.
- Unwinding before the report is rendered in a program whose exceptions record nothing: the frames of its trace are lost.
Holes in an anonymous class of a compiled cache file, because a program built on a cold cache has no such file to learn from.

## Watch out
`emit_load_symbol_to_reg` clobbers x9 on aarch64: a route kept in x9 across it sent CLI memory fatals to stderr.
A closure has runtime tag 10, outside the 4 to 7 range the copy helpers tested for heap values, so it was silently copied as a scalar. A program only fails when the source array dies before the result. A double-free message has no file or line: replace the entry of the failure routine with a breakpoint instruction in a copy of the binary, sign it again, and read the stack in the macOS crash report.

In the code: src/codegen_support/runtime/arrays (hash_union, hash_reindex, array_replace and siblings), tests/codegen/runtime_gc/copied_closure_owners.rs.
The first workers never show the problem, because they are forked before the server has threads. Only a worker forked later, after a crash or a planned recycle, is killed, with signal 6 and an "objc ... when fork() was called" line.

In the code: emit_web_curl_startup in src/codegen/frame.rs, elephc_curl_startup in crates/elephc-curl/src/abi.rs, tests/codegen/curl/web_workers.rs.
- `iterable` stays raw for final uses that nothing overrides, so both forms exist: accept `iterable` wherever `array|Traversable` is accepted, and the reverse.
- An override of a static method that widens a declared parameter still gets an empty argument through `static::`.
In the code: `PhpType::php_iterable`, `build_method_sig`, `ancestor_return_storage`, `emit_generator_constructor`.
- A deferred property-default error must take the type of the read it replaces: a branch on it failed validation when it was null.
- `constant()` with a computed name still reports no deprecation.
In the code: `rewrite_body` in scoped_include_units.rs, `deprecated_enum_cases` in initializer_reads.rs, `for_class_as`, `array_referenced_locals`.
The defect stayed hidden while `ReflectionReference::fromArrayElement` answered null. Once it worked, Symfony's VarCloner took this path on every profiled form page and overwrote live objects, which then crashed far away in the object-to-array cast.
A variable's cell carries no typed-reference guard. Attaching the property's guard needs a matching detach when the property lets go of the reference, otherwise legal later writes would be refused.
- An empty recorded trace counts as none, because a site that recorded nothing leaves the same value.
- A Throwable built by a runtime helper must allocate the whole payload. FiberError allocated only its message, and its line and previous link were read from the next heap block.
- A parameter assigned another storage type leaves several slots under one name. A trace must choose the live one at run time.
- An ordinary oversized POST is reported before `X-Powered-By` is queued, a multipart one after. Output that starts in no file leaves the origin out of every "headers already sent" message.
The static class aliases need rows in the table the run-time alias resolver scans, otherwise `new $alias` allocates the class without running its constructor.
In the code: src/include_data_rules.rs, crates/elephc-datafile/src/deferred.rs, src/codegen_support/runtime/objects/class_alias.rs
