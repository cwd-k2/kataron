# Gradual adoption on an existing application

## Starting point

The [Sqitch audit](../audit/sqitch.md) covered whole-program checking and third-party declarations. This trial adds contracts to the application's own methods. Use a private export of the pinned Git tree, include the library and executable, and run the original tests against the same export. Do not install a modified Sqitch.

```mermaid
flowchart TD
    A[Single lexical hash] --> B[Empty storage]
    C[Grouped lexicals] --> D[Unpack unknown pairs]
    E[Last array index] --> F[Unknown expression]
    F --> G[Hash store]
    B --> G
    D --> G
    G --> H[Unverified constructor]
    F --> I[Unverified append result]
```

The seven-method line collection uses a grouped array and hash declaration. The previous unpacker treated its empty hash like a hash receiving arbitrary pairs. The checker recognized the last array index in one loop pattern but missed it in value position. Adding the interface exposed two failures inside the collection and one in the plan's existing lazy initializer. Checking only the new declarations would miss all three.

## Target

```mermaid
flowchart TD
    A[Declare single or grouped] --> B{Initializer}
    B -->|Absent| C[Fresh lexical storage]
    B -->|Present| D[Consume input slots]
    E[Resolve array operand] --> F[Last index value]
    E --> G[Range evidence]
    F --> H[Element write]
    C --> H
    D --> H
    H --> I[Check implementation]
    J[External signature] --> I
    J --> K[Check existing callers]
    I --> L[Compare against original findings]
    K --> L
```

Model a newly empty collection separately from unknown contents. Use the existing declaration, alias and loop joins. A last index is an integer on normal completion, including -1 for an empty array. Evaluate an indirect operand once and keep its effects. The application contracts belong to the trial, outside the Rust inference engine. Compare every stage to the same unmodified baseline. Require the selected implementation to be clean and reject new findings anywhere.

## The untyped caller

The first two fixes left one new obligation in the existing application. The lazy reader passes the contents of a dynamic hash entry to a typed variadic constructor. A declaration of the expected element type would be circular evidence. The trial will separately test an ordinary Perl input guard on an exported copy. The native isa operator can establish a nominal class for a previously unknown scalar on its successful branch. It supplies no generic arguments or facts about field contents. Keep the original type on failure. A dynamic class expression is not a literal test. In a map, reuse normal list branch evaluation so the tested binding is refined before the result is collected.

## Comparing existing diagnostics after an edit

Inserting the guard exposed 110 position-based failures. Exact coordinates are the default and remain useful when the checkout is unchanged. Comparing by message or file totals would allow deleting an old bug to hide a new one. Add an explicit mode for both recording and comparing a baseline. Match a unique unchanged top-level statement in the same package and file, with the same diagnostic code, message and relative byte range. Use the original source, including contracts. Avoid storing the source itself in reports. Reject ambiguous moves. A finding inside changed code must still be reviewed, even at an identical offset. No baseline may excuse a strict target or an incomplete solve.

## Variadic argument ownership

A paired interface stored the element type of the rest parameter as one required value of the body's argument tuple. This let an unconditional shift or index claim a non-null value when no rest arguments were supplied. A destructured tail independently lost its element type.

```mermaid
flowchart TD
    A[Signature] --> B[Fixed prefix]
    A --> C[Repeated element]
    B --> D[Argument storage]
    C --> D
    D --> E[Read or destructure]
    D --> F[Forward arguments]
    D --> G[Consume first slot]
    G --> H{Prefix remains}
    H -->|Yes| D
    H -->|No| I[Possibly empty array]
    D --> J[Unknown write or join]
    J --> K[Discard positional evidence]
```

Keep aggregate element bounds even when positions are lost. Bind the additional evidence to the actual argument slot, so that reassignment, joins and nested callbacks use existing lifetimes. Avoid a parallel mutable cursor. Only materialize a prefix when the caller's position is known.

## Last-index writes

A last-index assignment used to update a fictitious scalar. Returning a copied argument list after truncating it could reproduce the caller's original arguments. Route the write through the array binding and the same origin invalidation as push and pop. Clear location and size evidence on every known alias. A general resize can introduce undefined slots. Do not preserve the previous tuple or advertise an exact new length.

The same omission applies to optional positional parameters before a repeated tail or at the end of a fixed signature. Store the declared positional types separately from the guaranteed count. A missing scalar reads as undef. A list contains only supplied values. A pop can see any reachable last position, including the final mandatory one. Forward only the proven prefix as fixed arguments.

## Implemented structure and review

```mermaid
flowchart TD
    A[Paired interface] --> B[Argument slot]
    C[Minimum length evidence] --> B
    B --> D[Scalar read or shift]
    B --> E[Unpack or forward]
    D --> F[Include undef if absent]
    E --> G[Join supplied elements]
    H[Array resize] --> I[Invalidate alias evidence]
    I --> B
    I --> J[Widen old tuple positions]
    K[Literal isa test] --> L[Ordinary branch refinement]
    L --> G
    G --> M[Check caller and body]
    F --> M
```

The parameter view borrows the prefix and repeated element from the slot. The length relation carries the proven lower bound and the element union survives loss of position information. There is no second argument cursor. Fixed mandatory signatures still use exact tuples. Optional and repeated parameters use the same read and removal rules. A shift consumes the first position. A pop joins all possible last values and discards exact positions. After positional information is lost, the result can be less precise. A forwarded optional suffix is conservatively joined when it cannot be placed exactly.

The grouped declaration now shares fresh storage initialization with an individual declaration. The last-index operand is evaluated once. Assignment and increment use array resize invalidation, including direct references. The checker does not reconstruct a new exact tuple or prove the absence of holes from the assigned number. Indirect targets with no established binding can still require review. A nominal guard in a map uses ordinary conditional evaluation. This replaces a separate branch evaluator that skipped refinements.

```mermaid
flowchart TD
    A[Full diagnostics] --> B{Strict target or incomplete solve}
    B -->|Yes| C[Block]
    B -->|No| D{Move comparison enabled}
    D -->|Yes| E{Unique unchanged statement}
    E -->|Yes| F[Relative span and statement digest]
    E -->|No| G[Require coordinates and any anchor]
    D -->|No| H[Absolute span]
    F --> I{Matching occurrence available}
    G --> I
    H --> I
    I -->|Yes| J[Consume once and report existing]
    I -->|No| C
```

Only the CLI comparison policy consults old reports. The opt-in index hashes top-level statements in files with findings once, then finds each containing statement by binary search. It does not persist source text. No anchor can establish behavioral equivalence. For example, edits elsewhere can change the values received by an unchanged sub. The [application run](../audit/sqitch.md#typing-one-application-module) exercises both comparison modes and rejects a bad caller, a bad return and a malformed input to the actual lazy reader. The three findings in the edited declaration were reviewed before recording the next baseline. No new baseline is recorded during the subsequent typing steps.

Mutation effects for the two writers are explicit in this trial. The test does not establish complete effect inference through nested object references. The Perl guard uses the native isa feature on Perl 5.40.1 and could raise the minimum Perl version of an upstream project. It remains confined to the disposable export.
