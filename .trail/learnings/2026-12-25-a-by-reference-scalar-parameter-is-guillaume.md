---
title: "A by-reference scalar parameter is boxed for closures too, and callers through an unknown callable box by parameter name"
author: Guillaume
date: 2026-12-25
branch: m5-sec-runtime
id: l-87f239b5
scope: repo
status: active
src: agent
---

## Decided
The by-reference widening pre-pass scans closures and arrow functions under the span-derived scope key, like functions. A call through a callable value boxes a raw scalar argument when any body widened a by-ref parameter of that name, because the signature inferred for the value still shows the declared type. Callee layouts stay keyed by function plus parameter, so the name match only boxes more.
In the code: ref_param_closures.rs, Checker::effective_ref_param_type, widen_closure_ref_params. ELEPHC_TRACE_REF_WIDEN=1 prints the decisions.

## Tried and ruled out
Copying the raw variable into a boxed cell and writing it back after the call: an escaped or aliased reference and a throw would lose or misplace writes, silently.

## Watch out
A boxed cell is always safe to hand a raw by-ref parameter, a raw cell is never safe to hand a boxed one. Widening decisions must fail towards boxing the caller.
