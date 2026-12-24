---
title: "A variable's storage layout is decided once, before any call that passes it by reference is lowered"
author: Guillaume
date: 2026-12-24
branch: m5-sec-runtime
id: l-3b79578d
scope: repo
status: active
src: agent
---

## Decided
A local that later becomes a reference (array element, closure use(&), property =&) is boxed from its first store. A by-reference scalar parameter keeps the caller's raw cell only when its body cannot rebind it (no =&, global, static, by-ref foreach or unset of it); otherwise the slot stays retypable.
## Tried and ruled out
Widening at the promotion point left already-lowered calls passing a box address as a raw scalar cell. Pinning every by-reference scalar parameter broke bodies that unset it and reuse the name with another type.
## Watch out
Still wrong and left open in beads elephc-npre and elephc-cnch: rebinding with =& to another type, and a typed int property bound to a local already passed by reference.
In the code: required_local_storage_type, array_ref_scan, Builder::pin_by_ref_parameter_slot, body_can_rebind.
