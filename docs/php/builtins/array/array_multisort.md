---
title: "array_multisort()"
description: "Sorts several arrays at once, as php does: the first array, then each following array or its sort flags (SORT_ASC, SORT_DESC and a sort type). String keys are kept and integer keys renumbered. Two plain variables take the native helper (two integer arrays or two boxed scalar arrays); every other shape, flags and any other count included, takes the prelude implementation."
---

## array_multisort()

```php
function array_multisort(array &$array1, ...$rest): bool
```

Sorts several arrays at once, as php does: the first array, then each following array or its sort flags (SORT_ASC, SORT_DESC and a sort type). String keys are kept and integer keys renumbered. Two plain variables take the native helper (two integer arrays or two boxed scalar arrays); every other shape, flags and any other count included, takes the prelude implementation.

**Parameters**:
- `$array1` (`array`), passed by reference
- `...$rest` - variadic: collects excess arguments into `$rest`.

**Returns**: `bool`

## Availability

| Compiled (AOT) | Magician (eval) |
|---|---|
| Available | Not available yet |

_No examples yet. Check `examples/` and `showcases/` for usage patterns._

## Internals

For how `array_multisort` is implemented in the compiler, see [the internals page](../../../internals/builtins/array/array_multisort.md).
