# Checkout quote

This small CGI endpoint quotes one item from an in-memory catalog. It never reserves inventory or charges the customer. The endpoint accepts the exact query form `sku=MUG&qty=2` with an uppercase SKU and a positive one- or two-digit quantity. An extra parameter, including a client-supplied price, fails validation.

Run these commands in `example/checkout` after installing the extension and CLI.

```sh
kataron-check --strict --verbose .
QUERY_STRING='sku=MUG&qty=2' perl -Ilib quote.pl
QUERY_STRING='sku=MUG&qty=3' perl -Ilib quote.pl
QUERY_STRING='sku=MUG&qty=9' perl -Ilib quote.pl
```

| Quantity | Subtotal (JPY) | Delivery (JPY) | Total (JPY) | Status |
| ---: | ---: | ---: | ---: | --- |
| 2 | 3,600 | 600 | 4,200 | 200 OK |
| 3 | 5,400 | 0 | 5,400 | 200 OK |
| 9 | — | — | — | 409 Conflict |

[Pricing.pm](lib/Pricing.pm) works with a typed item and returns a quote. Delivery is free from 5,000 yen. [quote.pl](quote.pl) owns CGI parsing, HTTP status and JSON serialization. The application validates the query during normal execution with `use Kataron;`.

## Reproduce the editor walkthrough

Open this directory as the workspace with `kataron-lsp` configured.

1. Hover over `$item` in the subtotal expression and `shipping` at its declaration. The checker infers `[Pure](Int) -> Int` for delivery.
2. Change `price` to `prcie` in the subtotal expression. Request a quick fix on the unknown field and apply the replacement. The downstream arithmetic diagnostics should clear too.
3. Replace `shipping($subtotal)` with `shipping($item->{sku})`. Inspect the type error and restore the integer argument. To see the same error in the CLI, save the broken edit and run `kataron-check --strict --verbose .` before repairing it.
4. Hover over `$quote` in the CGI script. Go to the definition of `Pricing::quote` to inspect the implementation.

## Inspect field types

Run `kataron-check --strict --types .` to see declaration types and `perl -Ilib receipt.pl` to print the receipt. In [receipt.pl](receipt.pl), hover over each key separately. The `item` key in `$order->{item}{price}` selects a product record. The `price` key selects its integer price. Hover over the variable name on the left or enable inlay hints to see the inferred result.

| Expression | Local variable | Inferred type |
| --- | --- | --- |
| `$order->{item}{sku}` | `$sku` | `Str` |
| `$order->{item}{price}` | `$price` | `Int` |
| `$price * $qty` | `$subtotal` | `Int` |
| `$order->{quote}{total}` | `$total` | `Int` |
| `$delivery->{tracking}` | `$tracking` | `Str` or `Undef` |
| `$tracking // 'pending'` | `$label` | `Str` |

Change only the final key of `$order->{item}{price}` to `sku`. Both keys exist. The inferred type of `$price` becomes `Str`, so the next line fails at multiplication. Restoring `price` clears the diagnostic.
