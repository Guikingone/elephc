---
title: "html_entity_decode()"
description: "Converts HTML entities in a string back into their corresponding characters. The decoder applies the caller's quote policy and named-entity table (HTML 4.01, HTML 5, XHTML, or the five XML names for ENT_XML1) and accepts UTF-8 and the Latin-1 spellings; any other encoding is rejected at compile time."
---

## html_entity_decode()

```php
function html_entity_decode(string $string, int $flags = 11, ?string $encoding = null): string
```

Converts HTML entities in a string back into their corresponding characters. The decoder applies the caller's quote policy and named-entity table (HTML 4.01, HTML 5, XHTML, or the five XML names for ENT_XML1) and accepts UTF-8 and the Latin-1 spellings; any other encoding is rejected at compile time.

**Parameters**:
- `$string` (`string`)
- `$flags` (`int`), default `11`, optional
- `$encoding` (`?string`), default `null`, optional

**Returns**: `string`

## Availability

| Compiled (AOT) | Magician (eval) |
|---|---|
| Available | Available |

_No examples yet. Check `examples/` and `showcases/` for usage patterns._

## Internals

For how `html_entity_decode` is implemented in the compiler, see [the internals page](../../../internals/builtins/string/html_entity_decode.md).
