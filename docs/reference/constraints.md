# Constraints and proofs

A signature's premises are assumptions inside its body. Every caller must establish the specialized premises. This applies to constrained aliases too.

```kataron
where<T: Type> (IsSubtype<T, Num>) {
    def Vector: Type = ArrayRef<T>;
}
sub twice<T: Type>($x: T): Num where IsSubtype<T, Num> {
    $x + $x
}
my $xs: Vector<Int> = [1, 2];
say twice(21);
```

The bound permits numeric operations on `T`. It does not justify manufacturing a value of an arbitrary `T` from a numeric literal. Both `Vector<Str>` and `twice('x')` leave an unsatisfied requirement.

## From instances to clauses

```kataron
def Printable: Type -> Prop = axiom();
impl Printable<Int> = axiom();
impl<T: Type> Printable<ArrayRef<T>> = axiom() where Printable<T>;

def nested: Printable<ArrayRef<ArrayRef<Int>>> = auto_prove();
def choice: IsSubtype<Str, Num> | IsSubtype<Int, Num> = auto_prove();
def identity: Implies<Printable<Str>, Printable<Str>> = auto_prove();
```

The recursive rule reduces a request for an array to one for its element. The base case establishes the nested goal. A disjunction needs one successful branch. Implication introduces a premise only for the enclosed derivation. Conjunction requires all components. An axiom is an explicit trust decision. The checker cannot certify the real-world truth of a project axiom.

## Dictionaries

```kataron
def Show<T: Type>: Type = +{ display: [Pure](T) -> Str };
impl Show<Int> = +{ display => sub ($n: Int): Str { "n=$n" } };
my $printer = resolve<Show<Int>>();
say $printer->{display}->(42);
```

A proposition makes a logical claim. A dictionary supplies methods that can run. The checker validates method bodies before registration. Resolution matches the expanded target, infers generic variables and checks the resulting premises. A missing or ambiguous instance fails. Definition order never selects between competing implementations.

## Checking certificates

Use the extension example's provider manifest for the following example.

```sh
mkdir -p target
kataron check --strict --explain --rules example/extension/kataron.rules.pt example/extension/constraints.pl
kataron prove --rules example/extension/kataron.rules.pt example/extension/constraints.pl > target/proof.json
kataron verify --rules example/extension/kataron.rules.pt target/proof.json example/extension/constraints.pl
```

Each source obligation has a position, a goal and a derivation. Verification reconstructs the current declarations, substitutions, local assumptions and observations. It rejects missing obligations, changed sites, fabricated steps and invalid premise references. A source certificate can justify static judgments. Skipping a runtime check additionally requires evidence for the actual operation or function being executed.

## Worked proofs

Run the following commands from the repository root with `kataron` on `PATH`. Each example uses only its own declarations or rules.

```sh
mkdir -p target
kataron prove --no-project-rules --strict example/proofs/logic.pl > target/logic.json
kataron verify --no-project-rules --strict target/logic.json example/proofs/logic.pl
for model in adder river; do
    file="example/proofs/$model.json"
    kataron prove --no-project-rules --rules "$file" > "target/$model-proof.json"
    kataron verify --no-project-rules --rules "$file" "target/$model-proof.json"
done
```

### Higher-order proofs and local assumptions

`example/proofs/logic.pl` starts with six proof terms. For instance, `bind` sequences two computations that receive continuations. The first computation supplies an `A`, the second uses it to obtain a computation for `B`, and the final continuation consumes that `B`. The checker validates these functions as terms during declaration checking.

The five exported certificates belong to the subsequent `auto_prove()` declarations. They use recursive instances for arrays and pairs, two levels of implication, a disjunction with a conjunction in its second branch, and a function subtype with record width and effect inclusion. `TreeOK<Bool>` is available inside one implication. Adding a separate `def leak: TreeOK<Bool> = auto_prove();` fails. Run `cargo test --test proof_terms` to exercise scope, invalid terms and individual changes to the certificate steps.

### A circuit built from NAND

`example/proofs/adder.json` starts from the four rows of the NAND truth table. A half adder produces a sum bit and the complement of its carry. Two half adders and another NAND produce a full adder. The low half feeds its carry into the high half, first for two bits and then for four.

An `add4` row contains two operands, carry in, sum and carry out. Four-bit words use two pairs of bits, most significant first. The two supplied goals are `15 + 0 + 1 = 16` and `9 + 11 + 1 = 21`. The finite-model test compares the entire derived relation against integer arithmetic, exports and replays a certificate for each of the 512 input combinations, and checks that incorrect carry wiring invalidates the evidence.

### Crossing the river

`example/proofs/river.json` records the bank of the farmer, wolf, goat and cabbage, in that order. The farmer may cross alone or take one passenger from the same bank. Every state must leave the goat supervised or alone. The supplied certificate establishes a path of seven crossings.

Minimality is checked separately. The test enumerates all 16 states by bit masks, compares all 10 safe states and 20 legal directed moves with the derived relations, and compares the reachable states at each exact distance from zero through seven. The destination first appears at seven. The absence of a shorter path is a finite enumeration result.

Run `cargo test --lib rules::tests` for both finite models.

See [refinements](syntax.md#refinements-and-contracts), [proof terms](syntax.md#proof-terms) and [provider trust](../rules/providers.md#proofs-and-trust).

## Literal decisions and closed judgments

[Integer decisions](https://github.com/cwd-k2/kataron/blob/main/example/proofs/integers.pl) compare a proof with its executable predicate. Signed integer literals in these predicates follow Perl spelling, including leading-zero octal. The supported fragment lowers comparisons and conjunctions to checked static instructions. The bundled `integer_infix` declaration separately authorizes a checked static function on two literal integers. Declaring a binary result type alone cannot authorize a proof. In ordinary Perl mode the remainder has the divisor's sign, so `-3 % 2 == 1`. A zero divisor, an unsupported literal or an unavailable arithmetic mode supplies no proof. The checker conservatively withholds remainder decisions for predicates declared in a file using a numeric pragma such as `use integer`. The arithmetic of static `def` functions is unchanged.

`IsEqual`, `IsDisjoint`, `IsSubtype` and `IsSubset` are closed, binary judgments. Use a source proposition and `auto_prove()` for these names. Neither a rule nor a project goal can introduce an alternative interpretation, including through a JSON cache. Recreate certificates after correcting a predicate that previously depended on a mistaken literal decision.
