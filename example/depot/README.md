# Depot

Depot is a single-warehouse order, purchasing and returns application written in Perl with Kataron. It uses a local journal and three command-line entry points. Amounts are integer yen. Prices include tax. All inputs are trusted local files or standard input from a trusted operator. There is no server or account authentication.

## Run an order through the warehouse

Install the Kataron Perl extension for Perl 5.40 or newer. From this directory:

```sh
kataron check --strict --types --no-project-rules .
dir=$(mktemp -d)
perl -Ilib bin/init.pl "$dir"
perl -Ilib bin/post.pl "$dir" commands 0 < demo/order.txt
perl -Ilib bin/report.pl "$dir" invoice o1
perl -Ilib bin/report.pl "$dir" stock
perl -Ilib bin/report.pl "$dir" finance
perl -Ilib bin/report.pl "$dir" audit
```

The example orders ten mugs, receives eight, sells three at a ten percent discount, collects payment, ships the parcel and refunds one sealed return. There are six mugs on hand and two inbound. The final finance report is:

```text
sales=3660 goods_margin=1640 receivable=0 payable=6400 cash=3660
```

Static checking is separate from execution. The three scripts use ordinary Perl module loading. There is no generated source, build step for the application or checker process during execution.

## Post a batch

Send one newline-terminated record per command to `post.pl DIR [commands|receipts|scanner] [expected-revision]`. The commands format uses a unique request ID followed by a verb and its fields, separated by single spaces. Names and IDs are case sensitive and contain 1–40 ASCII letters, digits, hyphens or underscores, starting with a letter or digit. Numeric inputs use unsigned decimal notation without leading zeros. A flag is 0 or 1. Use `local`, `domestic` or `island` for delivery zones.

| Verb and arguments after the request ID | Area |
| --- | --- |
| `ITEM sku price cost grams reorder` | Stock |
| `PRICE sku price cost` | Stock |
| `MIN sku reorder` | Stock |
| `SUSPEND sku flag` | Stock |
| `COUNT sku units` | Stock |
| `DAMAGE sku units` | Stock |
| `INSPECT sku units decision` | Stock |
| `VENDOR vendor days` | Purchasing |
| `HOLD vendor flag` | Purchasing |
| `BUY purchase vendor sku units cost` | Purchasing |
| `RECEIVE purchase units` | Purchasing |
| `SHORT purchase` | Purchasing |
| `REMIT purchase amount` | Purchasing |
| `CUSTOMER customer zone discount limit` | Accounts |
| `TERMS customer limit discount` | Accounts |
| `BLOCK customer flag` | Accounts |
| `PAY order amount` | Accounts |
| `REFUND order amount` | Accounts |
| `ORDER order customer` | Orders |
| `ZONE order zone` | Orders |
| `ADD order sku units` | Orders |
| `RESIZE order sku units` | Orders |
| `CONFIRM order` | Orders |
| `CANCEL order` | Orders |
| `PACK order` | Delivery |
| `UNPACK order` | Delivery |
| `SHIP order carrier tracking` | Delivery |
| `SCAN carrier tracking event` | Delivery |
| `REFUSE carrier tracking` | Delivery |
| `RETURN credit order sku units condition` | Delivery |
| `INBOUND supplier purchase units` | Purchasing with supplier verification |

Order lines reserve stock immediately. `RESIZE` with zero removes a line. A line retains the unit price, cost and weight at reservation time. `COUNT` replaces the physical count of sellable goods, including reserved goods. `INSPECT` takes `release` or `scrap`. Confirming invoices the order and reserves customer credit. `UNPACK` returns the order to confirmed status. Cancel a draft or confirmed order to release its inventory. Shipping consumes the reservation. A refused delivery reverses freight and goods. A delivered order accepts partial returns as `sealed` or `damaged`. Record cash refunds separately.

The optional revision prevents submitting a stale batch. Without it, retries with identical normalized commands return their original receipts. Reusing an ID for different data rejects the batch. Keep IDs starting with `slip-` and `scan-` for external feeds.

### External feeds

A receipts file uses four tab-separated fields. Provide an alphanumeric supplier, numeric slip number, purchase ID and quantity. The supplier must own the purchase. To receive the remaining mugs in the example:

```sh
printf 'kiln\t123\tp1\t2\n' | perl -Ilib bin/post.pl "$dir" receipts
```

The scanner accepts unquoted CSV with numeric sequence, uppercase carrier code, tracking number and event code. The following illustrates a delivery retry for a parcel already shipped with `SHIP order-id JP waybill`.

```text
101,JP,waybill,OD
102,JP,waybill,NA
103,JP,waybill,OD
104,JP,waybill,OK
```

`OD` starts one of at most three delivery attempts. `NA` records a failed attempt. `OK` completes delivery. `RT` receives a refused parcel after a failed attempt.

## Read reports

Run `report.pl DIR NAME [ID]`. Reports use a single consistent journal revision. Tables have a header and tab-separated columns sorted by identifier.

| Question | Reports |
| --- | --- |
| What is available, low or damaged? | `stock`, `restock`, `inspection` |
| What should we pack, collect or refund? | `orders`, `queue`, `balances`, `customers`, `invoice ORDER` |
| What is still in transit? | `purchases`, `vendors`, `manifest`, `exceptions` |
| What did we bill, pay and credit? | `finance`, `credits`, `receipt REQUEST` |
| Is the projection consistent? | `revision`, `audit` |

## Storage and scope

Use a private directory per warehouse on a local filesystem with advisory locks and atomic rename. The writer locks a separate file, replays the ledger into a new state, applies the entire batch, checks cross-ledger invariants and replaces the ledger only after a successful close. Errors discard the in-memory state. Readers open a single generation. There is no power-loss durability guarantee. Keep backups and do not edit historical commands or change their meaning without a version migration.

The ledger is limited to 10,000 commands and each batch to 500 lines. Replay cost grows with history. The model tracks customer credit, supplier debt and cash, not a statutory general ledger. Inventory valuation uses current catalog cost. Goods margin uses the cost captured on the order line.

## Verification

From the repository root, run `cargo test --locked --test depot`. With the Perl extension built, run `(cd perl && make test TEST_FILES=t/integration/depot.t)`. The acceptance test starts real processes, including competing stock reservations. The [measurement notes](../../docs/current/status.md#depot) distinguish the application from the optional synthetic workload.

## Preview a purchase budget

Run `perl -Ilib bin/report.pl DIR budget 450` to distribute up to 450 yen in stable SKU order. Supply a nonnegative whole yen amount with at most twelve digits and no leading zeros. The report counts available units and outstanding purchases toward the reorder point. It skips suspended products, buys only whole units and carries the balance to later SKUs. Pending is the residual shortage in units. The plan does not place orders or modify the journal.

[Allocation.pm](lib/Depot/Stock/Allocation.pm) separates an offer and a deferred line using a union of two packages. The exhaustive match turns either decision into a common table row. The preview uses catalog cost and excludes vendor discounts, freight and taxes beyond the prices already recorded. SKU order is a deterministic policy, with no claim of optimal allocation.
