# Binary input and settlement workflows

## Starting point at c33db9b

```mermaid
flowchart TD
    A[Literal unpack] --> B[Numeric fields]
    A --> C[One string field]
    A --> D[Mixed fields]
    B --> E[Numeric tuple]
    C --> F[String]
    D --> G[Unchecked]
    H[Depot order] --> I[Balance report]
    H --> J[Manual PAY command]
    K[Separate TSV files] --> L[Reconciliation]
```

A short numeric directive may produce no item. A following smaller field can still succeed and a fixed text field can produce the empty string. A field's ordinal in a template is therefore insufficient to determine its output position. Separately, a human-readable balance report includes liabilities and customer names, while the reconciliation tool needs only the positive amounts due. Hand conversion creates another place for amounts and order identifiers to diverge.

## Intended structure

```mermaid
flowchart TD
    A[Literal format] --> B[Field widths and repetitions]
    C[Input length evidence] --> D[Reachable output positions]
    B --> D
    D --> E[List slots]
    D --> F[Scalar result]
    G[Ordinary Perl] --> H[Compare projected types]
    E --> H
    F --> H
```

Bound the number of output fields independently of bytes consumed. Preserve optionality for short input. Keep image format knowledge in Perl. The application reads a fixed prefix, checks the fields it needs and reports a pixel budget without decoding image data.

```mermaid
flowchart TD
    A[Journal revision] --> B[Open invoices]
    A --> C[Revision check]
    B --> D[Review external transfers]
    E[Payment TSV] --> D
    E --> F[Normalize to PAY]
    F --> C
    C --> G[Replay and validate batch]
    G --> H[Publish once]
    G --> I[Reject without writes]
```

Keep the current journal format. Reuse existing validation, balance calculation, replay and locking. Review is read-only. Posting must reject a stale revision and avoid double collection on retry.

## Guard ordering discovered during review

A second probe assigned a new string-or-record value on the right of a reference test. Reapplying the left test on the successful edge selected a record even if the new value was a string.

```mermaid
flowchart TD
    L[Evaluate left] --> S[Skip right]
    L --> R[Refine left and evaluate right]
    S --> M[Join]
    R --> M
    M --> B[Reapply left to changed value]
    R --> D[Keep differences from join]
    D --> C[Select right edge]
    M --> C
    C --> F[Refine right only]
```

A true conjunction or false disjunction must have evaluated its right operand. Recover that state from the evaluation itself. A test on a previous value cannot narrow its replacement.

## Implementation and checks

```mermaid
flowchart TD
    A[Template and length facts] --> B[Projection]
    B --> C[Guaranteed count and possible types per slot]
    C --> D[Scalar or list context]
    D --> E[Perl header reader]
    E --> F[Error text or dimension record]
    F --> G[Evaluate short circuit]
    G --> H[Joined state]
    G --> I[Right operand changes]
    H --> J[Select branch]
    I --> J
    J --> K[Use dimensions after guard]
```

The projection bounds expansion at 256 fields. Fixed strings always produce a slot. A numeric field may fail to consume bytes, leaving those bytes for another field. Uncertain positions keep the union of possible results. The tests compare ten layouts at 34 byte lengths with Perl, in scalar and list contexts. A length guard followed by a write cannot certify the replacement. Dynamic layouts remain outside this model.

The checker records changes to bindings and facts on the evaluated right edge. The regression suite covers assignments and nested conditions. In Plack 1.0057 the fallthrough of the reference test in `_body` now excludes an outer `Str` alternative. The catalog records the narrower result at `Response.pm` line 103. All 20 provider errors retain their codes and locations. There are still 101 unchecked sites.

The [PNG tool](https://github.com/cwd-k2/kataron/tree/main/example/tools/png) reads 33 bytes. Dimensions agreed with Pillow on 550 local icons, of which 29 exceeded 16,384 pixels. Tests include every shorter prefix. It does not check CRCs or decode the pixel stream.

```mermaid
flowchart TD
    A[Ledger snapshot] --> B[Positive receivables]
    B --> C[Reconciliation report]
    D[Bank rows] --> C
    D --> E[Payment parser]
    E --> F[PAY batch with expected revision]
    F --> G[Locked journal]
    A --> G
    G --> H[Check revision and fresh IDs]
    H --> I[Apply existing payment rules]
    I --> J[Atomic publication]
    H --> K[Abort]
    I --> K
```

The [Depot walkthrough](https://github.com/cwd-k2/kataron/tree/main/example/depot) uses the same two transfers for review and posting. Revision checks protect against intervening journal updates. Review is optional and does not bind the bytes of the bank file. Posting permits partial payments. A duplicate transfer rejects the whole batch, while ordinary command replay retains its previous behavior. Integration tests include stale revisions, duplicates, invalid input and an overpayment after a valid first row. The strict workspace has 836 declarations in 58 files. [Fresh and incremental measurements](../current/status.md#depot) still show a large cost for a widely shared model edit. The synthetic consumers do not count towards the handwritten application goal.
