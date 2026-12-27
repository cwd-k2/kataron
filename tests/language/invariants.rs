use kataron::{Report, Workspace};
fn analyze(text: &str) -> Report {
    let mut w = Workspace::default();
    w.insert("check.pl", text.into());
    w.analyze().remove("check.pl").unwrap()
}
fn codes(text: &str) -> Vec<&'static str> {
    analyze(text).issues().iter().map(|d| d.code).collect()
}
fn valid(text: &str) {
    let r = analyze(text);
    assert!(r.issues().is_empty(), "{text}: {:?}", r.issues());
}
#[test]
fn constrained_alias() {
    let prefix = "where<T: Type> (IsSubtype<T, Num>) { def Vector: Type = ArrayRef<T>; }";
    valid(&format!("{prefix} my $v: Vector<Int> = [1];"));
    assert_eq!(
        codes(&format!("{prefix} my $v: Vector<Str> = ['bad'];")),
        ["Unproven"]
    );
}
#[test]
fn storage_forms() {
    valid("def Seq<T: Type>: Type = Array<T>; my @xs: Seq<Int>=(1,2);");
    for bad in [
        "def A: Type = Array<Int>; my $x: A=[1];",
        "def H: Type = Hash<Int>; my $x: H=+{};",
        "def A: Type = ArrayRef<Int>; my @x: A=(1);",
    ] {
        assert!(codes(bad).contains(&"InvalidType"), "{bad}");
    }
}
#[test]
fn nested_bound() {
    let s = "def User: Type=+{id:Int}; my $x: User=+{id=>external()}; $x->{id}='oops';";
    assert!(codes(s).contains(&"TypeMismatch"));
}
#[test]
fn recursive_unknowns() {
    for s in [
        "sub f($x){ f($x) } my $y=f(1);",
        "sub f(){g()} sub g(){f()}",
    ] {
        assert!(codes(s).contains(&"Unchecked"), "{s}");
    }
}
#[test]
fn exported_interface() {
    let mut w = Workspace::default();
    w.insert("A.pm","package A; use Exporter 'import'; our @EXPORT_OK=qw(Id ok); def Id: Type=Int; sub ok(){1} sub hidden(){1} 1;".into());
    for code in [
        "use A qw(Missing);",
        "use A qw(hidden); hidden();",
        "use A qw(Id); package B; my $x: Id=1;",
        "package P; def Id: Type=Int; package Q; sub foo($n: Id){$n}",
    ] {
        w.insert("check.pl", code.into());
        assert!(!w.analyze()["check.pl"].issues().is_empty(), "{code}");
    }
}

#[test]
fn kinds_and_intersections() {
    valid("def A: Type = Int & Num; my $n:A=1; def B: Type=(Int | Str) & Num; my $k:B=1;");
    valid(
        "def Pair<A: Type,B: Type>: Type=TupleRef<A,B>; def App<F: (Type, Type) -> Type, A: Type, B: Type>: Type=F<A,B>; my $x: App<Pair,Int,Str>=[1,'ok'];",
    );
    valid(
        "sub same<F: Type -> Type,T: Type>[Pure]($x:F<T>): F<T> {$x} my $xs:ArrayRef<Int>=same([1]);",
    );
}
#[test]
fn symbolic_rows() {
    valid("sub local_only<E: Effect>[E - Network]($f: [E]() -> Int): Int where IsDisjoint<E, Network> { $f->() }
         sub read[IO](): Int {1} my $v=local_only(\\&read);");
    assert!(
        codes("sub bad<E: Effect>[E - IO]($f: [E]() -> Int): Int { $f->() }")
            .contains(&"EffectMismatch")
    );
    valid(
        "def Filter<E: Effect>: Effect = E & IO; sub apply<E: Effect>[Filter<E>]($f: [E]() -> Int): Int where IsSubset<E, IO> { $f->() }",
    );
}
#[test]
fn logic() {
    valid("def IsPositive($n: Int): Prop = $n > 0; def p: IsPositive(42) = auto_prove(); def a: IsSubtype<Str,Num> | IsSubtype<Int,Num> = auto_prove();
         def b: Implies<CanRead<Int>, CanRead<Int>> = auto_prove();");
    assert_eq!(
        codes("def a: IsSubtype<Str,Num> | IsSubtype<Str,Int> = auto_prove();"),
        ["Unproven"]
    );
}

#[test]
fn dictionaries() {
    let pre = "def Show<T: Type>: Type=+{display:[Pure](T) -> Str}; impl Show<Int> = +{display=>sub[Pure]($x:Int):Str{\"$x\"}};";
    valid(&format!(
        "{pre} my $d=resolve<Show<Int>>(); my $s: Str=$d->{{display}}->(42);"
    ));
    assert!(codes(&format!("{pre} resolve<Show<Str>>();")).contains(&"Unproven"));
    assert!(
        codes(&format!(
            "{pre} impl Show<Int> = +{{display=>sub[Pure]($x:Int):Str{{'n'}}}};"
        ))
        .contains(&"OverlappingImpl")
    );
}

#[test]
fn through_alias() {
    let s = "my $x: +{ id: Int | Undef }=+{id=>1}; my $alias=$x; if (defined $x->{id}){ $alias->{id}=undef; my $n:Int=$x->{id}; }";
    assert_eq!(codes(s), ["TypeMismatch"]);
    assert!(
        codes("my $x: +{ id: Int }=+{id=>external()}; my $alias=$x; $alias->{id}='wrong';")
            .contains(&"TypeMismatch")
    );
}
#[test]
fn call_context() {
    valid(
        "sub choose () {wantarray ? (1,2) : 'ok'} my $x:Str=choose(); my ($a:Int,$b:Int)=choose(); choose();",
    );
}
#[test]
fn isolated_updates() {
    let mut w = Workspace::default();
    w.insert("a", "package Math; sub rate(){1}".into());
    w.insert("b", "my $r:Int=Math::rate();".into());
    w.insert("c", "package Other; sub title(){'s'}".into());
    let mut s = w.snapshot();
    for code in [
        "package Math; sub rate(){'x'}",
        "package Math; sub levy(){'x'}",
        "package Math; sub rate(){1}",
    ] {
        w.insert("a", code.into());
        s.update(&w, "a");
        assert!(!s.rechecked().contains("c"));
        for (p, r) in w.analyze() {
            assert_eq!(s.reports()[&p].issues(), r.issues());
            assert_eq!(s.reports()[&p].symbols(), r.symbols())
        }
    }
}
#[test]
fn literal_and_dependent_predicates() {
    for (head, ok, bad) in [
        (
            "def Range: Type=+{min:Int,max:Int} { $_->{min} <= $_->{max} };",
            "my $x:Range=+{min=>1,max=>3};",
            "my $x:Range=+{min=>3,max=>1};",
        ),
        (
            "def Vec<T: Type>: Type=ArrayRef<T> { scalar @$_ > 0 };",
            "my $v:Vec<Int>=[1];",
            "my $v:Vec<Int>=[];",
        ),
        (
            "sub span($lo:Int,$hi:Int { $_ >= $lo }):Int { $lo }",
            "span(1,3);",
            "span(3,1);",
        ),
        (
            "def Positive($x:Int): Prop=$x>0; def Even($x:Int): Prop=$x%2==0; def Good($n:Int): Prop=Positive($n) & Even($n); def G: Type = Int { Good($_) };",
            "my $x:G=2;",
            "my $x:G=3;",
        ),
    ] {
        valid(&format!("{head} {ok}"));
        assert!(
            codes(&format!("{head} {bad}")).contains(&"TypeMismatch"),
            "{head} {:?}",
            codes(&format!("{head} {bad}"))
        );
    }
}
#[test]
fn editing_a_call_can_create_a_cycle() {
    let mut w = Workspace::default();
    w.insert("x", "sub estimate(){1}".into());
    let mut s = w.snapshot();
    w.insert("x", "sub estimate(){estimate()}".into());
    s.update(&w, "x");
    assert_eq!(s.reports()["x"].issues(), w.analyze()["x"].issues());
    assert_eq!(s.reports()["x"].issues()[0].code, "Unchecked");
}
#[test]
fn writes_through_a_second_call() {
    let declarations = "def R: Type=+{n:Int|Undef}; sub clear($r:R):Void { $r->{n}=undef; return } sub relay($r:R):Void { clear($r); return } sub read_only($r:R):Int{1} my $r:R=+{n=>1}; my $s=$r;";
    valid(&format!(
        "{declarations} if(defined $r->{{n}}) {{ read_only($r); my $n:Int=$r->{{n}}; }}"
    ));
    let r = analyze(&format!(
        "{declarations} if(defined $r->{{n}}) {{ relay($s); my $n:Int=$r->{{n}}; }}"
    ));
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(
        r.issues()[0].message.contains("initializer"),
        "{:?}",
        r.issues()
    );
}
#[test]
fn absent_fields_are_not_disjoint() {
    valid("my $x: +{k?:Int} & +{k?:Str} = +{};");
    assert_eq!(
        codes("def impossible: IsDisjoint<+{ k?: Int }, +{ k?: Str }> = auto_prove();"),
        ["Unproven"]
    );
}

#[test]
fn record_contract_follows_typed_results_but_not_a_later_rebinding() {
    let api = r#"
def Row: Type = +{ units: Int };
sub fetch<T: Type>($table: HashRef<T>, $id: Str): T { $table->{$id} // die }
sub change($row: Row): Int { $row->{units} += 1; $row->{units} }
sub use_row($table: HashRef<Row>): Int {
    my $row = fetch($table, 'key');
    my $alias = $row;
    change($row);
    BODY
    return $alias->{units};
}
"#;
    valid(&api.replace("BODY", "$row = +{}; $row->{other} = 'ok';"));
    for (body, code) in [
        ("$row->{units} = 2.5;", "TypeMismatch"),
        ("$alias->{units} = 'bad';", "TypeMismatch"),
        ("$alias->{typo} = 1;", "UnknownField"),
        (
            "my $copy = $table->{a} // die; $copy->{units} = 2.5;",
            "TypeMismatch",
        ),
    ] {
        let src = api.replace("BODY", body);
        let site = src.find(body).unwrap()..src.find(body).unwrap() + body.len();
        let report = analyze(&src);
        assert!(
            report
                .issues()
                .iter()
                .any(|issue| issue.code == code && site.contains(&issue.span.start)),
            "{body}: {:?}",
            report.issues()
        );
    }
}

#[test]
fn hash_iteration_projects_values_and_preserves_typed_references() {
    for spelling in ["%$rows", "%{$rows}", "$rows->%*"] {
        let source = format!(
            r#"
sub sum($rows: HashRef<+{{ units: Int }}>): Int {{
    my $total = 0;
    for my $row (values {spelling}) {{ $total += $row->{{units}}; }}
    return $total;
}}
"#
        );
        valid(&source);
        let bad = source.replace("$total += $row->{units}", "$row->{units} = 2.5");
        assert_eq!(codes(&bad), ["TypeMismatch"], "{spelling}");
    }
    valid("sub f($x: HashRef<Int>){while (my ($k, $v) = each %$x) { my $n: Int = $v }}");
    assert_eq!(codes("sub f($x: Int) { my @k = keys %$x }"), ["Unchecked"]);
}

#[test]
fn interpolation_checks_nested_fields_and_leaves_literal_text_alone() {
    let src = r#"sub label($x: +{ row: +{ id: Int } }): Str { "id=$x->{row}{id}" }"#;
    valid(src);
    let bad = src.replace("{id}", "{unknown}");
    let report = analyze(&bad);
    assert_eq!(report.issues()[0].code, "UnknownField");
    assert!(bad[report.issues()[0].span.clone()].contains("unknown"));
    valid(&bad.replace("id=$", "id=\\$"));
    valid(&bad.replace('"', "'"));
}
