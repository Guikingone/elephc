---
title: "fputs()"
description: "Alias of fwrite()."
---

## fputs()

```php
function fputs(mixed $stream, string $data, int $length = null): mixed
```

Alias of fwrite().

**Parameters**:
- `$stream` (`mixed`)
- `$data` (`string`)
- `$length` (`int`), default `null`, optional

**Returns**: `mixed`

## Availability

| Compiled (AOT) | Magician (eval) |
|---|---|
| Available | Available |

_No examples yet. Check `examples/` and `showcases/` for usage patterns._

## Internals

For how `fputs` is implemented in the compiler, see [the internals page](../../../internals/builtins/io/fputs.md).
