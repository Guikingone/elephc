---
title: "header_register_callback()"
description: "Registers the callback that runs once, right before the response headers are sent."
---

## header_register_callback()

```php
function header_register_callback(mixed $callback): bool
```

Registers the callback that runs once, right before the response headers are sent.

**Parameters**:
- `$callback` (`mixed`)

**Returns**: `bool`

## Availability

| Compiled (AOT) | Magician (eval) |
|---|---|
| Available | Not available yet |

_No examples yet. Check `examples/` and `showcases/` for usage patterns._

## Internals

For how `header_register_callback` is implemented in the compiler, see [the internals page](../../../internals/builtins/misc/header_register_callback.md).
