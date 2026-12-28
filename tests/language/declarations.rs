#[path = "../common/command.rs"]
mod command;
use kataron::{Certificates, Workspace};
use std::{fs, process::Command};

const APP: &str = r#"use v5.40;
use Kataron;
def Id: Type = Int;
def Pair<a: Type, b: Type>: Type = +{ first: a, second: b };
def Positive: Type = Id { $_ > 0 };
package Key {
    def __PACKAGE__: Type { value: Int }
    sub unwrap($self): Int { $self->{value} }
}
sub Key($v: Int): Key { bless +{value => $v}, 'Key' }
package Both {
    def __PACKAGE__<A: Type, B: Type>: Type { value: +{ first: A, second: B } }
    sub value($self): +{ first: A, second: B } { $self->{value} }
}
sub Both<A: Type, B: Type>($v: +{ first: A, second: B }): Both<A,B> { bless +{value => $v}, 'Both' }
package Neither { def __PACKAGE__: Type; } sub Neither(): Neither { bless +{}, 'Neither' }
def Choice<A: Type, B: Type>: Type = Both<A,B> | Neither;
def Audit: Effect = axiom();
def Network: Effect = axiom();
impl Printable<Int> = axiom();
impl<A: Type> Printable<ArrayRef<A>> = axiom() where Printable<A>;
impl Offline<Audit> = axiom();
impl<E: Effect> Safe<E> = axiom() where Offline<E>;
def proof1: Printable<ArrayRef<Int>> = auto_prove(); def proof2: Safe<Audit> = auto_prove();
def proof3: IsSubset<Audit, Audit | Network> = auto_prove();
def proof4: IsSubtype<Pair<Id, Str>, +{ first: Int }> = auto_prove();
sub copy_id($x: Id): Id { $x }
my $n: Positive = 42; say copy_id($n);
"#;

#[test]
fn inline_declarations_agree_with_execution_and_proof_replay() {
    let dir = std::env::temp_dir().join(format!("kataron-decls-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let script = dir.join("app.pl");
    fs::write(&script, APP).unwrap();
    let cli = env!("CARGO_BIN_EXE_kataron");
    let output = Command::new(cli)
        .current_dir(&dir)
        .arg("run")
        .arg(&script)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"42\n");
    let mut w = Workspace::default();
    w.insert("app.pl", APP.into());
    let report = &w.analyze()["app.pl"];
    assert!(report.issues().is_empty(), "{report:?}");
    assert!(
        report
            .evidence()
            .iter()
            .any(|p| p.goal == "main::copy_id [Pure]")
    );
    let proofs: Vec<_> = report
        .evidence()
        .iter()
        .filter(|p| !p.goal.ends_with("[Pure]"))
        .collect();
    assert_eq!(proofs.len(), 4);
    for proof in proofs {
        assert!(APP[proof.span.clone()].starts_with("def "));
    }
    let proofs = Certificates::from([("app.pl".into(), report.evidence().to_vec())]);
    assert!(
        w.verify_sources(&proofs).unwrap()["app.pl"]
            .issues()
            .is_empty()
    );
    w.insert("app.pl", APP.replace("Printable<Int>", "Printable<Str>"));
    assert!(
        !w.verify_sources(&proofs).unwrap()["app.pl"]
            .issues()
            .is_empty()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn perl_text_is_inert_and_coordinates_are_original() {
    let src = r#"use Kataron;
my $q = q{
def Ghost: Type = Str;
def proof5: IsSubtype<Int, Str> = auto_prove();
};
my $multiline = '
impl Printable<Num> = axiom();
impl Printable<Int> = axiom();
';
my $s = <<'END';
impl Printable<Int> = axiom();
END
=pod

def proof6: IsSubtype<Int, Str> = auto_prove();

=cut

def Row: Type = +{
    id: Int, # 日本語 ;
    text: Str
};
def proof7: IsSubtype<Row, +{ id: Int }> = auto_prove();
def proof8: Printable<Int> = auto_prove();
my $note = '水😀'; my $id: Int = 'bad';
__DATA__
def proof9: IsSubtype<Int, Str> = auto_prove();
"#;
    let mut w = Workspace::default();
    w.insert("x", src.into());
    let report = &w.analyze()["x"];
    assert_eq!(report.evidence().len(), 1, "{report:?}");
    assert_eq!(
        report.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["Unproven", "TypeMismatch"]
    );
    assert_eq!(&src[report.issues()[1].span.clone()], "'bad'");
    let doc = w.docs.get_mut("x").unwrap();
    let at = src.find("'bad'").unwrap();
    assert_eq!(
        doc.position(at).1,
        "my $note = '水😀'; my $id: Int = ".encode_utf16().count()
    );
    doc.replace(at..at + 5, "1");
    assert_eq!(w.analyze()["x"].issues().len(), 1);
}

#[test]
fn provider_edits_invalidate_other_files() {
    let mut w = Workspace::default();
    w.insert("p.pm", "impl Printable<Int> = axiom();".into());
    w.insert(
        "c.pl",
        "use Kataron; def proof10: Printable<Int> = auto_prove();".into(),
    );
    let mut snap = w.snapshot();
    assert!(snap.reports()["c.pl"].issues().is_empty());
    w.insert("p.pm", "impl Printable<Str> = axiom();".into());
    assert!(!snap.update(&w, "p.pm"));
    assert_eq!(snap.reports()["c.pl"].issues()[0].code, "Unproven");
}

#[test]
fn bad_rules_cannot_establish_evidence() {
    for bad in [
        "impl<A: Type> Printable<A> = axiom() where Other<B>;",
        "impl IsSubtype<Int, Str> = axiom();",
        "impl<A: Type> Printable<ArrayRef<A>> = axiom() where Missing<Bad>;",
        "impl Readable<Unknown> = axiom();",
        "impl<A: Type, A: Type> Printable<A> = axiom();",
    ] {
        let mut w = Workspace::default();
        w.insert("x", format!("use Kataron; {bad}"));
        let r = w.analyze();
        assert!(
            r["x"].issues().iter().any(|i| i.code == "InvalidRule"),
            "{bad}"
        );
        assert!(r["x"].evidence().is_empty());
    }
}
#[test]
fn one_syntax_in_all_blocks_and_materialized_providers() {
    let src = r#"use v5.40;
use Kataron;
BEGIN {
    my $name = 'Generated';
    my $base = 'Int';
    def $name: Type = $base;
    for my $item (qw(Int Str)) {
        impl Printable<$item> = axiom();
    }
}
UNITCHECK {
    def Local: Type = Int;
    impl<A: Type> Printable<ArrayRef<A>> = axiom() where Printable<A>;
}
{
    def Choice<A: Type>: Type = A | Undef;
    def check: IsSubtype<Generated, Num> = auto_prove();
}
sub fetch($id: Generated): Local {
    def Count: Type = Int;
    def print_int: Printable<ArrayRef<Int>> = auto_prove();
    my $copy: Count = $id;
    say $copy;
    $copy
}
sub run[IO]($id: Generated): Local { fetch($id) }
run(41);
"#;
    let mut w = Workspace::default();
    w.insert("app.pl", src.into());
    assert!(
        w.analyze()["app.pl"]
            .issues()
            .iter()
            .any(|i| i.code == "Unchecked")
    );
    let frozen = command::ok("materialize", src);
    w.insert("app.pl", frozen.clone());
    let r = &w.analyze()["app.pl"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    assert!(
        r.evidence()
            .iter()
            .any(|p| p.goal == "Printable<ArrayRef<Int>>")
    );
    assert!(r.evidence().iter().any(|p| p.goal == "IsSubtype<Int, Num>"));
    w.insert("app.pl", frozen.replace("[IO]", "[Pure]"));
    assert_eq!(w.analyze()["app.pl"].issues()[0].code, "EffectMismatch");
}

#[test]
fn lexical_defs_capture_parameters_and_restore_the_previous_binding() {
    let source = r#"
def Item: Type = Int;
sub keep<T: Type>($x: T): T {
    my $first: Item = 1;
    def Item: Type = Str;
    def Alias: Type = T;
    def Pair<U: Type>: Type = +{ x: Alias, y: U };
    my $pair: Pair<Item> = +{ x => $x, y => 'ok' };
    {
        def Item: Type = Num;
        my $n: Item = 0.5;
    }
    my $last: Item = 'ok';
    my $copy: Alias = $x;
    $copy
}
my $outer: Item = keep(42);
"#;
    let mut w = Workspace::default();
    w.insert("app.pl", source.into());
    let mut snap = w.snapshot();
    let report = &snap.reports()["app.pl"];
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    let location = |needle: &str| source.find(needle).unwrap() + needle.find("Item").unwrap();
    for (usage, decl) in [
        ("$first: Item", "Item: Type = Int"),
        ("Pair<Item>", "Item: Type = Str"),
        ("$n: Item", "Item: Type = Num"),
        ("$last: Item", "Item: Type = Str"),
        ("$outer: Item", "Item: Type = Int"),
    ] {
        let symbol = report
            .symbols()
            .iter()
            .find(|s| s.span.start == location(usage))
            .unwrap();
        assert_eq!(symbol.def.span.start, location(decl), "{usage}");
    }
    for revision in [source.replace("def Item: Type = Str;", ""), source.into()] {
        w.insert("app.pl", revision);
        snap.update(&w, "app.pl");
        assert_eq!(snap.reports()["app.pl"], w.analyze()["app.pl"]);
    }
}

#[test]
fn lexical_defs_are_private_and_ordered() {
    for (src, reason) in [
        (
            "sub f { def Secret: Type = Int; 1 } my $x: Secret = 1;",
            "unknown type Secret",
        ),
        (
            "sub f { my $x: Later = 1; def Later: Type = Int; 1 }",
            "unknown type Later",
        ),
        (
            "sub f { def T: Type = Int; def T: Type = Str; 1 }",
            "duplicate name T",
        ),
        ("{ def T: Type = Int; } { my $x: T = 1; }", "unknown type T"),
        (
            "my $f = sub { def T: Type = Int; 1 }; my $x: T = 1;",
            "unknown type T",
        ),
    ] {
        let mut w = Workspace::default();
        w.insert("app.pl", src.into());
        let report = &w.analyze()["app.pl"];
        assert!(
            report.issues().iter().any(|d| d.message.contains(reason)),
            "{src} {:?}",
            report.issues()
        );
    }
    let mut w = Workspace::default();
    w.insert("P.pm", "package P; our @EXPORT_OK = qw(Private Public); def Public: Type = Int; sub f { def Private: Type = Int; def Public: Type = Str; 1 }".into());
    w.insert(
        "app.pl",
        "use P qw(Public); my $x: Public = 1; my $y: P::Private = 1;".into(),
    );
    let r = &w.analyze()["app.pl"];
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(r.issues()[0].message.contains("P::Private"));
}

#[test]
fn static_type_functions_share_application_and_erase_before_perl() {
    let src = r#"use v5.40;
use Kataron;
def Id = Int;
def Optional<T: Type> = T | Undef;
def optional($t: Type): Type { $t | Undef }
def Maybe = optional;
def Box = def<T: Type> { +{ value: T } };
def twice($f: Type -> Type, $t: Type): Type {
    my $once = $f->($t);
    return $f->($once);
}
def Matrix = twice(ArrayRef, Id);
def Nested = twice<def ($t: Type) { Box($t) }, Int>;
def A = twice(Maybe, Int);
def B = twice(Optional, Int);
def Group<T: Type>($b: Type) { TupleRef<T, $b> }
def Pair = Group(Int)<Str>;
def zero(): Type = Int;
def N = zero();
my $m: Matrix = [[42]];
my $x: Nested = +{ value => +{ value => 42 } };
my $v: Optional(Int) = undef;
say $x->{value}->{value};
"#;
    let mut w = Workspace::default();
    w.insert("app.pl", src.into());
    let r = &w.analyze()["app.pl"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, expected) in [
        ("Matrix", "ArrayRef<ArrayRef<Int>>"),
        ("Nested", "+{ value: +{ value: Int } }"),
        ("A", "Int | Undef"),
        ("B", "Int | Undef"),
        ("Pair", "TupleRef<Int, Str>"),
        ("N", "Int"),
    ] {
        let symbol = r
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == name)
            .unwrap();
        assert_eq!(symbol.notation(), expected);
    }
    assert_eq!(command::ok("run --strict", src), "42\n");
}

#[test]
fn static_type_functions_reject_wrong_groups_and_runtime_code() {
    for bad in [
        "def F<T: Type>($b: Type) { T | $b } def A = F(Int, Str);",
        "def F<T: Type, U: Type> = T | U; def A = F<Int>(Str);",
        "def F = Int; def A = F();",
        "def F = def ($t: Type) { $t = Int; $t };",
        "def F($t: Type) { my $x = $t; my $x = Int; $x }",
        "def F($t: Type) { say $t; Int }",
        "def F($t: Type) { $unbound }",
        "def F: Type -> Type = def<A: Type, B: Type> { A };",
        "def F = sub ($x) { $x };",
        "sub runtime($x) { die 'must not run' } def F = runtime(Int);",
        "def F = Type;",
    ] {
        let mut w = Workspace::default();
        w.insert("bad.pl", bad.into());
        let r = &w.analyze()["bad.pl"];
        assert!(
            r.issues().iter().any(|d| d.code == "InvalidType"),
            "{bad}: {:?}",
            r.issues()
        );
    }
}

#[test]
fn package_type_dependencies_resolve_without_making_locals_forward_visible() {
    let mut w = Workspace::default();
    let source = "package Model; def A = B; def B = wrap(Id); def wrap($t: Type) { ArrayRef<$t> } def Id = Int; my $list: A = [1];";
    w.insert("Model.pm", source.into());
    let r = &w.analyze()["Model.pm"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    let cyclic = source.replace("def Id = Int;", "def Id = A;");
    w.insert("Model.pm", cyclic);
    let r = &w.analyze()["Model.pm"];
    assert!(r.issues().iter().any(|i| i.code == "InvalidType"));
    assert!(!r.symbols().iter().any(|s| s.declaration && s.name == "A"));
}

#[test]
fn higher_order_application_keeps_the_constructors_lexical_environment() {
    let mut w = Workspace::default();
    w.insert(
        "capture.pl",
        r#"
def Twice<F: Type -> Type, T: Type> = F<F<T>>;
sub go<T: Type>($x: T): T {
    def With<U: Type> = +{ x: T, y: U };
    def Alias = With;
    def A = Twice<Alias, Int>;
    def B = Twice(def ($u: Type) { +{ x: T, y: $u } }, Int);
    my $pair: A = +{ x => $x, y => +{ x => $x, y => 2 } };
    $x
}
"#
        .into(),
    );
    let r = &w.analyze()["capture.pl"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in ["A", "B"] {
        let symbol = r
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == name)
            .unwrap();
        assert_eq!(symbol.notation(), "+{ x: T, y: +{ x: T, y: Int } }");
    }
}

#[test]
fn static_integers_branch_lazily_and_preserve_classifications() {
    let src = r#"use v5.40;
use Kataron;
def Double = def ($n: Int) { $n * 2 };
def Div($n: Int): Int {
    my $a = $n - 1;
    if ($a == 0) { return Double<21>; } else { 84 / $a }
}
def X = Div(1);
def Y = Div(3);
def Z = -2 + 5 * 9 - 7 % 3;
def choose($n: Int): Type { if ($n < 0) { Str } else { Int } }
def Selected = choose(X);
my $x: Selected = 42;
say $x;
"#;
    let mut w = Workspace::default();
    w.insert("static.pl", src.into());
    let r = &w.analyze()["static.pl"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in ["X", "Y", "Z"] {
        assert_eq!(
            r.symbols()
                .iter()
                .find(|s| s.declaration && s.name == name)
                .unwrap()
                .notation(),
            "42"
        );
    }
    assert_eq!(command::ok("run --strict", src), "42\n");
    for bad in [
        "def X = 1 / 0;",
        "def X = 1 % 0;",
        "def X = 9223372036854775807 + 1;",
        "def X = if (1 == 1) { 2 } else { Str };",
        "def X = if (1 == 1) { 2 } else { die() };",
        "def X($n: Int): Int { $n = 2; $n }",
        "def X($n: Int): Type { $n + 1 }",
        "def X($n: Int) { X($n) }",
    ] {
        w.insert("bad.pl", bad.into());
        assert!(
            w.analyze()["bad.pl"]
                .issues()
                .iter()
                .any(|d| d.code == "InvalidType"),
            "{bad}"
        );
    }
}

#[test]
fn static_library_distinguishes_tuple_positions_from_unknown_lengths() {
    let mut w = Workspace::default();
    w.insert(
        "app.pl",
        r#"use Kataron::Meta::Seq qw(sequence at take);
use Kataron::Meta::Row qw(field);
use Kataron::Meta::Type qw(nullable);
def Row = +{ id: Int, tag?: Str };
def Id = field<Row, 'id'>;
def Tags = field(Row, 'tag');
def Dynamic = field(HashRef<Int>, 'id');
def Items = sequence(TupleRef<Int, Str>);
def First = at(take(Items, 1), -1);
def Before = at(Items, -3);
def After = at(Items, 2);
def Maybe = at(sequence(ArrayRef<Int>), 0);
def Wrapped<T: Type> = HashRef<T>;
def collect_first($xs: Seq<Type>): Type = ArrayRef(Wrapped<at($xs, 0)>);
def FirstRow = collect_first(Items);
"#
        .into(),
    );
    let r = &w.analyze()["app.pl"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, expected) in [
        ("Id", "Int"),
        ("Tags", "Str | Undef"),
        ("Dynamic", "Int | Undef"),
        ("Before", "Undef"),
        ("After", "Undef"),
        ("First", "Int"),
        ("Maybe", "Int | Undef"),
        ("FirstRow", "ArrayRef<HashRef<Int>>"),
    ] {
        assert_eq!(
            r.symbols()
                .iter()
                .find(|s| s.declaration && s.name == name)
                .unwrap()
                .notation(),
            expected
        );
    }
}

#[test]
fn inline_static_modules_share_effect_and_proof_bindings() {
    let src = r#"use v5.40;
use Kataron;
use Kataron::Meta::Rule qw(fact);
use Kataron::Meta::Theory qw(unary_goal);
use Kataron::Meta::Type qw(Optional);
use Kataron::Meta::Effect qw(without_effects union_effects common_effects);
def prop: Rule = fact('Printable', 'Int');
def check: Goal = unary_goal('Printable', 'Int');
def p: Printable<Int> = auto_prove();
def Allowed: Effect = without_effects<union_effects<IO, State>, common_effects<IO, State>>;
sub answer[Allowed](): Optional<Int> { 42 }
say answer();
"#;
    assert_eq!(command::ok("run --strict", src), "42\n");
    let mut w = Workspace::default();
    w.insert("bad.pl", "use Kataron::Meta::Effect qw(without_effects); sub bad[without_effects<IO, IO>]() { say 42 }".into());
    assert!(
        w.analyze()["bad.pl"]
            .issues()
            .iter()
            .any(|d| d.code == "EffectMismatch"),
        "{:?}",
        w.analyze()
    );
}

#[test]
fn static_functions_are_values_across_groups_and_classifications() {
    let src = r#"use v5.40;
use Kataron;
use Kataron::Meta::Seq qw(sequence at map_types);
use Kataron::Meta::Type qw(nullable);
def add($a: Int)($b: Int): Int { $a + $b }
def Twice($f: Int -> Int, $x: Int): Int { $f->($f->($x)) }
def X = Twice(add(2), 38);
def Plus = def ($a: Int) { def ($b: Int) { $a + $b } };
def Y = Plus<1>(41);
def App($f: (Int -> Int) -> Int, $x: Int): Int { $f->(add($x)) }
def W = App(def ($fn: Int -> Int) { $fn->(40) }, 2);
def Q = Twice(def ($n: Int) { $n + 2 }, 38);
def F($f: Type -> Type, $t: Type): Type { $f->($t) }
def A = F(nullable, Int);
def Pick<T: Type>($i: Int): Type { if ($i == 1) { T } else { Str } }
def Selected = Pick<Int>(1);
def Map = map_types;
def Items = sequence(TupleRef<Int, Str>);
def Z = at(Map(ArrayRef, Items), 0);
def B = at(Map(def ($t: Type) { $t | Undef }, Items), 0);
def C = at(Map(def<T: Type> { +{ value: T } }, Items), 1);
def D = at(Map(nullable, Items), 1);
my $x: Pick(Int)<1> = 42;
say $x;
"#;
    let mut w = Workspace::default();
    w.insert("app.pl", src.into());
    let r = &w.analyze()["app.pl"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, expected) in [
        ("X", "42"),
        ("Y", "42"),
        ("W", "42"),
        ("Q", "42"),
        ("A", "Int | Undef"),
        ("Selected", "Int"),
        ("Z", "ArrayRef<Int>"),
        ("B", "Int | Undef"),
        ("C", "+{ value: Str }"),
        ("D", "Str | Undef"),
    ] {
        let s = r
            .symbols()
            .iter()
            .find(|s| s.declaration && s.name == name)
            .unwrap();
        assert_eq!(s.notation(), expected, "{name}");
    }
    assert_eq!(command::ok("run --strict", src), "42\n");
}

#[test]
fn higher_order_checks_all_groups_before_reducing() {
    for bad in [
        "def X = add(20,22);",
        "def X = add(20)(Str);",
        "def X = add(20)(22)(1);",
        "def X = twice(ArrayRef, 1);",
        "def X = twice(add, 1);",
        "def X = twice(def ($n: Int) { Str }, 1);",
        "def X = if (1 == 1) { add(1) } else { ArrayRef };",
        "def X: Int -> Int = def ($a: Str) { 1 };",
        "def X = intrinsic::map(add(1), intrinsic::sequence(TupleRef<Int>));",
        "def X = twice(sub { 0 }, 1);",
        "my $x: add(20)(22) = 42;",
    ] {
        let mut w = Workspace::default();
        w.insert("bad.pl", format!("def add($x: Int)($y: Int): Int = $x + $y; def twice($f: Int -> Int, $x: Int) = $f->($f->($x)); {bad}"));
        let r = &w.analyze()["bad.pl"];
        assert!(
            r.issues().iter().any(|d| d.code == "InvalidType"),
            "{bad}: {:?}",
            r.issues()
        );
    }
}

#[test]
fn static_products_preserve_component_types_and_group_boundaries() {
    let mut w = Workspace::default();
    let defs = r#"
def split_count($n: Int): (Int, Int) = ($n / 2, $n % 2);
def restore($parts: (Int, Int)): Int {
    my ($whole, $rest) = $parts;
    $whole * 2 + $rest
}
def Restored = restore(split_count(43));
def apply_pair($pair: (Int -> Int, Int)): Int {
    my ($f, $n) = $pair;
    $f->($n)
}
def Answer = apply_pair((def ($i: Int) { $i - 1 }, Restored));
"#;
    w.insert("pair.pt", format!("package PairExample; {defs}"));
    let r = &w.analyze()["pair.pt"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (key, expected) in [("Restored", "43"), ("Answer", "42")] {
        assert_eq!(
            r.symbols()
                .iter()
                .find(|s| s.name == key && s.declaration)
                .unwrap()
                .notation(),
            expected
        );
    }
    for bad in [
        "def X = restore(21, 1);",
        "def X = restore((21, Str));",
        "def X = restore((21, 0, 1));",
        "def X($n: Int) { my ($x, $y) = $n; $x }",
        "def X($n: Int) { my ($x, $x) = split_count($n); $x }",
        "def X($n: Int) { my ($x, $y, $z) = split_count($n); $x }",
        "def X = if (2 > 1) { (1, Int) } else { (1, 2) };",
    ] {
        w.insert("pair.pt", format!("package PairExample; {defs} {bad}"));
        let r = &w.analyze()["pair.pt"];
        assert!(
            r.issues().iter().any(|d| d.code == "InvalidType"),
            "{bad}: {:?}",
            r.issues()
        );
    }
}

#[test]
fn static_binders_share_classifications_and_delay_open_type_tests() {
    let mut w = Workspace::default();
    let library = r#"package Calculus;
use Kataron::Meta::Seq qw(at);
our @EXPORT_OK = qw(Plus Step Branch Group Wrap);
def Plus<N: Int>($x: Int): Int { N + $x }
def Step<F: Int -> Int, N: Int> = F(N);
def Branch<X: Seq<Type>>($n: Int) = at(X, $n);
def Group<T: Type>($t: Type) = TupleRef<T, $t>;
def choose($t: Type): Type { if (intrinsic::same_type($t, Int)) { Str } else { Bool } }
def Wrap<T: Type> = choose(T);
"#;
    w.insert("Calculus.pt", library.into());
    w.insert(
        "use.pl",
        r#"use Calculus qw(Plus Step Branch Group Wrap);
def Z = Plus<2>(40);
def A = Step(Plus(1), 41);
def B = Branch(intrinsic::sequence(TupleRef<Int>))(0);
def One = Group(Int);
def P = One(Str);
def W = Wrap(Int);
def U = Wrap(Num);
my $x: W = 'str';
"#
        .into(),
    );
    let r = w.analyze();
    for report in r.values() {
        assert!(report.issues().is_empty(), "{:?}", report.issues())
    }
    for (key, expected) in [
        ("Z", "42"),
        ("A", "42"),
        ("B", "Int"),
        ("P", "TupleRef<Int, Str>"),
        ("W", "Str"),
        ("U", "Bool"),
    ] {
        assert_eq!(
            r["use.pl"]
                .symbols()
                .iter()
                .find(|s| s.name == key && s.declaration)
                .unwrap()
                .notation(),
            expected
        );
    }
}

#[test]
fn effect_functions_are_checked_values_with_lexical_capture() {
    let mut w = Workspace::default();
    w.insert(
        "effects.pl",
        r#"
def Network: Effect = axiom();
def Drop: Effect -> Effect = def<E: Effect> { E - Network };
def run_twice($f: Effect -> Effect, $e: Effect): Effect { $f->($f->($e)) }
def A = run_twice(Drop, IO | Network);
def X: IsSubset<A, IO> = auto_prove();
def Y: IsSubset<IO, A> = auto_prove();
def With<Extra: Effect>($base: Effect): Effect { Extra | $base }
def Add = With(Network);
def B: Effect = Add(Pure);
def Z: IsSubset<B, Network> = auto_prove();
def choose($n: Int): Effect { if ($n > 1) { IO } else { Pure } }
def Q: IsSubset<choose(1), Pure> = auto_prove();
"#
        .into(),
    );
    let r = &w.analyze()["effects.pl"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    assert_eq!(r.evidence().len(), 4);
    for bad in [
        "def Bad: Effect -> Effect = def<E: Effect> { E - Int };",
        "def Bad: Effect -> Effect = def<E: Effect> { E - unknown };",
        "def Bad: Effect -> Effect = def<E: Effect> { say E };",
        "def Bad($x: Effect): Type { $x }",
        "def Bad($x: Type): Effect { $x }",
        "def Bad: Effect = Int;",
    ] {
        w.insert("bad.pl", bad.into());
        let r = &w.analyze()["bad.pl"];
        assert!(
            r.issues().iter().any(|d| d.code == "InvalidType"),
            "{bad}: {:?}",
            r.issues()
        );
    }
}

#[test]
fn computed_components_use_the_captured_slots_and_the_actual_type() {
    let mut w = Workspace::default();
    let defs = r#"
def choose($t: Type): Type { if (intrinsic::same_type($t, Int)) { Str } else { Bool } }
def Box<T: Type> = +{ value: choose(T) };
def build($n: Int) = def ($t: Type) {
    +{ input: $t, meta.name?: TupleRef<choose($t), if ($n > 0) { $t } else { Int }> }
};
def A = build(0)(Num);
def B = build(1)<Str>;
def C = Box(Int);
"#;
    w.insert("nested.pl", defs.into());
    let r = &w.analyze()["nested.pl"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (key, expected) in [
        ("A", "+{ input: Num, meta.name?: TupleRef<Bool, Int> }"),
        ("B", "+{ input: Str, meta.name?: TupleRef<Bool, Str> }"),
        ("C", "+{ value: Str }"),
    ] {
        assert_eq!(
            r.symbols()
                .iter()
                .find(|s| s.declaration && s.name == key)
                .unwrap()
                .notation(),
            expected
        );
    }
    for bad in [
        "def Bad($n: Int) = +{ key: $n };",
        "def Bad($n: Int) = +{ key: choose(Int), key: Str };",
        "def Bad = build(1)(Void);",
        "sub f<T: Type>($x: T) { def Bad = choose(T); }",
        "sub f<T: Type>($x: T) { def Bad = choose(ArrayRef<T>); }",
    ] {
        w.insert("nested.pl", format!("{defs} {bad}"));
        let r = &w.analyze()["nested.pl"];
        assert!(
            r.issues().iter().any(|d| d.code == "InvalidType"),
            "{bad}: {:?}",
            r.issues()
        );
    }
}
