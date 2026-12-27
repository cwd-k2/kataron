use super::{API, inferred};
use kataron::Workspace;

#[test]
fn declarations_work_without_source_and_preserve_call_site_types() {
    let mut w = Workspace::default();
    w.insert("types/Shop/Catalog.pt", API.into());
    w.insert(
        "app.pl",
        r#"
use Shop::Catalog qw(product lookup Item);
my $item: Item=product(1);
my $cost=$item->{price};
my $label=lookup('tea');
my $qty=Shop::Catalog->stock(1);
my $bad=product('tea');
"#
        .into(),
    );
    let r = w.analyze();
    assert!(r["types/Shop/Catalog.pt"].issues().is_empty());
    let app = &r["app.pl"];
    inferred(app, "$cost", "Int");
    inferred(app, "$label", "Str");
    inferred(app, "$qty", "Int");
    assert_eq!(app.issues().len(), 1, "{:?}", app.issues());
    assert_eq!(app.issues()[0].code, "TypeMismatch");
    assert_eq!(
        app.origin(&app.issues()[0]).unwrap().def.file,
        "types/Shop/Catalog.pt"
    );
}

#[test]
fn public_contract_checks_plain_body_in_either_file_order() {
    for (stub, source) in [("a.pt", "z.pm"), ("z.pt", "a.pm")] {
        let mut w = Workspace::default();
        w.insert(stub, API.into());
        w.insert(
            source,
            r#"package Shop::Catalog; use Exporter 'import';
our @EXPORT=qw(stock);
sub product { my $id=shift; return +{ name=>'tea',price=>$id }; }
sub stock { my ($klass,$sku)=@_; return 'bad'; }
1;"#
            .into(),
        );
        w.insert(
            "app.pl",
            "use Shop::Catalog; my $amount=product(3)->{price};".into(),
        );
        let r = w.analyze();
        assert!(r[stub].issues().is_empty());
        assert!(
            r["app.pl"].issues().is_empty(),
            "{:?}",
            r["app.pl"].issues()
        );
        inferred(&r["app.pl"], "$amount", "Int");
        let lib = &r[source];
        inferred(lib, "$id", "Int");
        inferred(lib, "$sku", "Int");
        assert_eq!(lib.issues().len(), 1, "{:?}", lib.issues());
        assert_eq!(lib.issues()[0].code, "TypeMismatch");
    }
}

#[test]
fn invalid_interfaces_publish_no_partial_bindings() {
    for extra in [
        "sub bad($x: Int): Int { $x }",
        "sub untyped;",
        "sub missing($x): Int;",
        "sub defaulted($x: Int = 1): Int;",
        "sub computed($x: Int = produce()): Int;",
        "sub reordered($x: Int = undef, $y: Int): Int;",
        "use Other (init());",
        "BEGIN { die 'side effect' }",
        "package Second;",
        "my $x=1;",
        "print 1;",
        "1;",
    ] {
        let mut w = Workspace::default();
        w.insert("A.pt", format!("package A; sub value(): Int; {extra}"));
        w.insert("app.pl", "my $x=A::value();".into());
        let reports = w.analyze();
        assert!(
            reports["A.pt"]
                .issues()
                .iter()
                .any(|d| d.code == "InvalidInterface"),
            "{extra} {:?}",
            reports["A.pt"].issues()
        );
        inferred(&reports["app.pl"], "$x", "Unchecked");
    }
}

#[test]
fn explicit_source_and_duplicate_contracts_are_not_silently_replaced() {
    let mut w = Workspace::default();
    w.insert("A.pt", "package A; sub value(): Int;".into());
    w.insert("A.pm", "package A; sub value(): Str { 'x' }".into());
    w.insert("app.pl", "my $x=A::value();".into());
    let r = w.analyze();
    assert!(
        r["A.pt"]
            .issues()
            .iter()
            .any(|d| d.code == "InterfaceConflict")
    );
    inferred(&r["app.pl"], "$x", "Str");
    w.insert("A.pm", "package A; sub value($x) { $x }".into());
    assert!(
        w.analyze()["A.pt"]
            .issues()
            .iter()
            .any(|d| d.code == "InterfaceConflict")
    );
    w.insert("A.pm", "package A; sub value(): Int { 1 }".into());
    assert!(w.analyze().values().all(|r| r.issues().is_empty()));
    w.insert("B.pt", "package A; sub value(): Str;".into());
    assert!(
        w.analyze()
            .values()
            .flat_map(|r| r.issues())
            .any(|d| d.code == "DuplicateDefinition")
    );
}

#[test]
fn removing_or_repairing_a_contract_does_not_leave_a_stale_binding() {
    let mut w = Workspace::default();
    w.insert("app.pl", "my $n=A::value();".into());
    let mut snapshot = w.snapshot();
    for (path, text, want) in [
        ("A.pt", Some("package A; sub value(): Int;"), "Int"),
        ("A.pm", Some("package A; sub value { 1 }"), "Int"),
        ("A.pt", Some("package A; sub value(): Str;"), "Str"),
        ("A.pm", None, "Str"),
        ("A.pt", Some("package A; sub value(): Str {1}"), "Unchecked"),
        ("A.pt", Some("package A; sub value(): Num;"), "Num"),
        ("A.pt", None, "Unchecked"),
    ] {
        if let Some(text) = text {
            w.insert(path, text.into())
        } else {
            w.docs.remove(path);
        }
        snapshot.update(&w, path);
        inferred(&snapshot.reports()["app.pl"], "$n", want);
        assert_eq!(&w.analyze(), snapshot.reports(), "{path} {text:?}");
    }
}

#[test]
fn effect_bounds_and_defaults_survive_indirect_workspace_changes() {
    let mut w = Workspace::default();
    w.insert(
        "Catalog.pt",
        "package Catalog; our @EXPORT=qw(price); sub price[Pure](): Int;".into(),
    );
    w.insert(
        "Catalog.pm",
        "package Catalog; sub price { Data::get() }".into(),
    );
    w.insert("Data.pm", "package Data; sub get { 1 }".into());
    w.insert("app.pl", "use Catalog; my $n=price();".into());
    let mut snapshot = w.snapshot();
    for body in ["'wrong'", "say 2; 1", "2"] {
        w.insert("Data.pm", format!("package Data; sub get {{ {body} }}"));
        snapshot.update(&w, "Data.pm");
        let fresh = w.analyze();
        for (p, r) in fresh {
            assert_eq!(r.issues(), snapshot.reports()[&p].issues());
            assert_eq!(r.symbols(), snapshot.reports()[&p].symbols());
        }
        assert_eq!(
            snapshot.reports()["Catalog.pm"].issues().is_empty(),
            body == "2",
            "{body}"
        );
        inferred(&snapshot.reports()["app.pl"], "$n", "Int");
    }
}

#[test]
fn opt_in_exports_do_not_leak_implementation_defaults() {
    let mut w = Workspace::default();
    w.insert(
        "A.pm",
        "package A; use Exporter 'import'; our @EXPORT = qw(price); sub price { 1 }".into(),
    );
    w.insert(
        "A.pt",
        "package A; our @EXPORT_OK = qw(price); sub price(): Int;".into(),
    );
    w.insert("default.pl", "use A; my $cost = price();".into());
    w.insert("named.pl", "use A qw(price); my $cost = price();".into());
    let r = w.analyze();
    inferred(&r["default.pl"], "$cost", "Unchecked");
    inferred(&r["named.pl"], "$cost", "Int");
}

#[test]
fn interface_self_requires_class_evidence_in_the_implementation() {
    for (body, valid) in [
        (
            "my ($class) = @_; my $h=+{}; bless $h, $class; return $h",
            true,
        ),
        ("return bless +{}, 'Client'", true),
        ("return bless +{}, 'Other'", false),
        ("return +{}", false),
        ("return $_[0]", false),
    ] {
        let mut w = Workspace::default();
        w.insert(
            "Client.pt",
            "package Client; sub new($class: Str): __PACKAGE__;".into(),
        );
        w.insert(
            "Client.pm",
            format!("package Client; sub new {{ {body} }} 1;"),
        );
        let r = w.analyze();
        let issues = &r["Client.pm"].issues();
        assert_eq!(issues.is_empty(), valid, "{body}: {issues:?}");
        if !valid {
            assert_eq!(issues[0].code, "TypeMismatch", "{body}: {issues:?}");
        }
    }
}

#[test]
fn projected_getters_read_private_layouts_only_inside_the_owner() {
    let mut w = Workspace::default();
    w.insert(
        "Item.pt",
        r#"package Item;
        def __PACKAGE__: Type { meta: +{ code: Int } }
        sub code($self: __PACKAGE__): Int;
    "#
        .into(),
    );
    let source = "package Item; sub meta { $_[0]->{meta} } sub code { $_[0]->meta->{code} }";
    w.insert("Item.pm", source.into());
    w.insert(
        "Other.pt",
        "package Other; sub fetch($item: Item): Int;".into(),
    );
    w.insert(
        "Other.pm",
        "package Other; sub fetch { $_[0]->meta->{code} }".into(),
    );
    let mut state = w.snapshot();
    assert!(state.reports()["Item.pm"].issues().is_empty());
    assert!(
        state.reports()["Other.pm"]
            .issues()
            .iter()
            .any(|d| d.code == "Unchecked")
    );
    w.insert("Item.pm", source.replace("->{code}", "->{typo}"));
    state.update(&w, "Item.pm");
    assert_eq!(state.reports(), &w.analyze());
    assert!(
        state.reports()["Item.pm"]
            .issues()
            .iter()
            .any(|d| d.code == "UnknownField")
    );
}

#[test]
fn static_type_bodies_work_inline_and_in_interfaces() {
    let source = "package Shapes; our @EXPORT_OK = qw(Box); def box($t: Type): Type { +{ value: $t } } def Box = box;";
    for path in ["Shapes.pt", "Shapes.pm"] {
        let mut w = Workspace::default();
        w.insert(path, source.into());
        w.insert(
            "app.pl",
            "use Shapes qw(Box); my $x: Box(Int) = +{ value => 42 };".into(),
        );
        let mut snapshot = w.snapshot();
        for report in snapshot.reports().values() {
            assert!(report.issues().is_empty(), "{path}: {:?}", report.issues());
        }
        w.insert(path, source.replace("value: $t", "value: Str"));
        snapshot.update(&w, path);
        let r = &snapshot.reports()["app.pl"];
        assert_eq!(r.issues(), w.analyze()["app.pl"].issues());
        assert!(
            r.issues().iter().any(|d| d.code == "TypeMismatch"),
            "{path}: {:?}",
            r.issues()
        );
    }
}

#[test]
fn static_modules_export_computations_and_check_proofs_without_perl() {
    let mut w = Workspace::default();
    w.insert(
        "Calc.pt",
        r#"package Calc;
our @EXPORT_OK = qw(double);
def double($n: Int): Int { $n * 2 }
def Answer: Int = double(21);
def Identity<P: Prop>: (P) -> P = def ($p) { $p };
impl Printable<Int> = axiom();
def checked: Printable<Int> = auto_prove();
"#
        .into(),
    );
    w.insert("app.pl", "use Calc qw(double); def N = double(21);".into());
    let reports = w.analyze();
    for r in reports.values() {
        assert!(r.issues().is_empty(), "{:?}", r.issues())
    }
    inferred(&reports["app.pl"], "N", "42");
}
