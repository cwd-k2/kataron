# Constraints and proofs

A signature's premises are assumptions inside its body. Every caller must establish the specialized premises. This applies to constrained aliases too.

```kataron
where<T: Type> (IsSubtype<T, Num>) {
    def Vector: Type = ArrayRef<T>;
}
sub twice<T: Type>[Pure]($x: T): Num where IsSubtype<T, Num> {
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
impl Show<Int> = +{ display => sub[Pure]($n: Int): Str { "n=$n" } };
my $printer = resolve<Show<Int>>();
say $printer->{display}->(42);
```

A proposition makes a logical claim. A dictionary supplies methods that can run. The checker validates method bodies before registration. Resolution matches the expanded target, infers generic variables and checks the resulting premises. A missing or ambiguous instance fails. Definition order never selects between competing implementations.

## Checking certificates

Use the checkout's provider manifest for the following example.

```sh
kataron-check --strict --explain example/extension/constraints.pl
kataron-check --prove example/extension/constraints.pl > proof.json
kataron-check --verify proof.json example/extension/constraints.pl
```

Each source obligation has a position, a goal and a derivation. Verification reconstructs the current declarations, substitutions, local assumptions and observations. It rejects missing obligations, changed sites, fabricated steps and invalid premise references. A source certificate can justify static judgments. Skipping a runtime check additionally requires evidence for the actual operation or function being executed.

See [refinements](syntax.md#refinements-and-contracts), [proof terms](syntax.md#proof-terms) and [provider trust](rules.md#proofs-and-trust).
