use kataron::{
    Certificates, Workspace,
    rules::{Rules, Term},
};
const MANIFEST: &[u8] = include_bytes!("../../example/extension/kataron.rules.json");
const EXAMPLE: &str = include_str!("../../example/extension/effects.pl");

fn workspace(src: &str) -> Workspace {
    let mut w = Workspace::default();
    w.set_rules(Rules::parse([MANIFEST]).unwrap());
    w.insert("app.pl", src.to_owned());
    w
}
fn codes(src: &str) -> Vec<&'static str> {
    workspace(src).analyze()["app.pl"]
        .issues()
        .iter()
        .map(|x| x.code)
        .collect()
}
fn passes(src: &str) {
    let r = workspace(src).analyze();
    assert!(
        r["app.pl"].issues().is_empty(),
        "{src} {:?}",
        r["app.pl"].issues()
    );
}

#[test]
fn inclusion_is_structural_and_policies_are_project_propositions() {
    passes(
        "use Kataron; def Network: Effect = axiom(); def Audit: Effect = axiom(); def proof1: IsSubset<Pure, IO> = auto_prove(); def proof2: IsSubset<IO | Exn, Exn | IO> = auto_prove(); def proof3: Offline<Pure> = auto_prove();",
    );
    assert_eq!(
        codes(
            "use Kataron; def Network: Effect = axiom(); def Audit: Effect = axiom(); def proof4: IsSubset<IO, Pure> = auto_prove(); def proof5: Offline<Network> = auto_prove();"
        ),
        ["Unproven"; 2]
    );
    assert_eq!(
        codes(
            "use Kataron; def Network: Effect = axiom(); def Audit: Effect = axiom(); def proof6: IsSubset<e, IO> = auto_prove();"
        ),
        ["InvalidType"]
    );
    passes(
        "sub run<f: Type>[Pure]($f: f): Int where IsSubtype<f, [Pure]() -> Int> { $f->() } run(sub {42});",
    );
}
#[test]
fn effects_are_instantiated_at_each_call_and_propagate_across_functions() {
    let apply = "sub apply<a: Type, b: Type, e: Effect>[e]($x: a, $f: [e](a) -> b): b { $f->($x) }";
    let src = format!(
        "{apply}
        sub pure[Pure](): Int {{apply(1,sub ($x){{$x}})}}
        sub noisy[IO](): Int {{apply(1,sub ($x){{say $x; $x}})}}
        sub wrap<e: Effect>[IO | e]($f: [e](Int) -> Int): Int {{ say 'call'; apply(1,$f) }}"
    );
    passes(&src);
    assert_eq!(
        codes(&src.replace("noisy[IO]", "noisy[Pure]")),
        ["EffectMismatch"]
    );
    let missing = format!("{apply} sub unknown($x0: Int): Int; apply(1,\\&unknown);");
    assert!(codes(&missing).contains(&"Unproven"));
}
#[test]
fn repeated_variables_accumulate_effects_and_bounds_do_not_leak() {
    let src = "sub both<e: Effect>[e]($f: [e]() -> Int, $g: [e]() -> Int): Int { $f->(); $g->() }
        sub task[Network](): Int;
        sub wrapper[Network | IO](): Int { both(sub {say 1;1}, \\&task) }";
    passes(src);
    assert_eq!(
        codes(&src.replace("[Network | IO]", "[Network]")),
        ["EffectMismatch"]
    );
    let bound = "sub limited<e: Effect>[IO]($f: [e]() -> Int): Int where IsSubset<e, IO> { $f->() }
        limited(sub {say 'ok'; 1});";
    passes(bound);
    assert_eq!(
        codes(&bound.replace(" where IsSubset<e, IO>", "")),
        ["EffectMismatch"]
    );
    assert_eq!(
        codes(&format!(
            "{bound} sub task[Network](): Int; limited(\\&task);"
        )),
        ["Unproven"]
    );
    assert_eq!(
        codes(
            "sub cycle<e: Effect, f: Effect>[Pure]($x: [e]() -> Int, $y: [f]() -> Int): Int where IsSubset<e, f> & IsSubset<f, e> {$x->()}"
        ),
        ["EffectMismatch"]
    );
}
#[test]
fn perl_effect_rules_can_inspect_callbacks_but_not_forge_observations() {
    let source = "sub consume<e: Effect>[Pure]($f: [e]() -> Int): Int { 1 }
                sub caller[Pure](): Int {consume(sub {say 1; 42})}";
    passes(source);
    let extra=br#"{"version":2,"rules":[{"name":"notify","head":["emits","Audit"],"body":[["call","main::consume"],["callback_effect","0","IO"]]}]}"#;
    let mut w = workspace(source);
    w.set_rules(Rules::parse([MANIFEST, extra]).unwrap());
    assert!(
        w.analyze()["app.pl"]
            .issues()
            .iter()
            .any(|i| i.code == "EffectMismatch")
    );
    let mut missing = workspace(source);
    missing.set_rules(Rules::parse([extra.as_slice()]).unwrap());
    assert!(
        missing.analyze()["app.pl"]
            .issues()
            .iter()
            .any(|i| i.code == "InvalidDerivation")
    );
    for name in ["callback_effect", "callback_row", "IsSubset", "IsSubtype"] {
        let manifest = format!(
            r#"{{"version":2,"rules":[{{"name":"bad","head":["{name}","IO"],"body":[]}}]}}"#
        );
        assert!(Rules::parse([manifest.as_bytes()]).is_err());
    }
}
#[test]
fn effect_certificates_cover_source_calls_rule_steps_and_obligations() {
    passes(EXAMPLE);
    let w = workspace(EXAMPLE);
    let proof: Certificates = w
        .analyze()
        .into_iter()
        .map(|(k, r)| (k, r.into_evidence()))
        .collect();
    let xs = &proof["app.pl"];
    assert!(xs.iter().any(|x| {
        x.goal
            .contains("remote IsSubset<Audit | Network, Audit | Network>")
    }));
    let verify = |p: &Certificates| w.verify_sources(p).unwrap()["app.pl"].issues().is_empty();
    assert!(verify(&proof));
    for rule in [
        "service/remote",
        "audit/remote",
        "effect inclusion",
        "effect union",
        "effect substitution",
        "operation",
        "callback effects",
    ] {
        let mut p = proof.clone();
        let step = p
            .get_mut("app.pl")
            .unwrap()
            .iter_mut()
            .flat_map(|e| e.steps.iter_mut())
            .find(|s| s.rule.as_deref() == Some(rule))
            .unwrap();
        step.judgment.push(Term::from("forged"));
        assert!(!verify(&p), "{rule}");
    }
    let mut p = proof.clone();
    p.get_mut("app.pl").unwrap().pop();
    assert!(!verify(&p));
    let changed = workspace(&EXAMPLE.replace("lookup('remote')", "lookup('cached')"));
    assert!(
        !changed.verify_sources(&proof).unwrap()["app.pl"]
            .issues()
            .is_empty()
    );
    assert!(codes(&EXAMPLE.replace("[Audit | Network]", "[Network]")).contains(&"EffectMismatch"));
    assert!(
        codes(&EXAMPLE.replace("local_only(sub { apply", "local_only(sub { say 1; apply"))
            .contains(&"Unproven")
    );
}
#[test]
fn open_rows_preserve_tails_and_reject_fabrication() {
    let keep = "sub keep<r: Row>($row: +{ id: Int, ..r }): +{ id: Int, ..r } { $row }";
    let src =
        format!("{keep} my %row=(id=>1,name=>'x'); my $v=keep(\\%row); my $s: Str=$v->{{name}};");
    passes(&src);
    assert_eq!(codes(&src.replace(": Str", ": Int")), ["TypeMismatch"]);
    assert_eq!(
        codes(&keep.replace("{ $row }", "{ +{id=>1} }")),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes(&format!("{keep} keep(+{{name=>'x'}});")),
        ["MissingField"]
    );
    assert_eq!(
        codes(&format!("{keep} keep(+{{id=>'bad'}});")),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes(&format!(
            "{keep} my $v=keep(+{{id=>1,x=>2}}); $v->{{x}}='bad';"
        )),
        ["TypeMismatch"]
    );
    assert!(
        codes(
            "sub same<r: Row>($x: +{ id: Int, ..r }, $y: +{ id: Int, ..r }): Int{1}
       same(+{id=>1,a=>1},+{id=>1,b=>1});"
        )
        .contains(&"RowMismatch")
    );
}

#[test]
fn effect_sets_are_distinct_from_types_and_function_inclusion_records_the_row() {
    let src = "use Kataron; def Network: Effect = axiom(); def Audit: Effect = axiom(); def proof7: Cacheable<Audit> = auto_prove(); def proof8: IsSubtype<[Pure](Int) -> Int, [IO](Int) -> Int> = auto_prove();";
    let r = workspace(src).analyze();
    assert!(r["app.pl"].issues().is_empty());
    let trace = &r["app.pl"].evidence()[1].steps;
    assert!(
        trace
            .last()
            .unwrap()
            .premises
            .iter()
            .any(|&i| trace[i].rule.as_deref() == Some("effect inclusion"))
    );
    assert_eq!(
        codes(
            "use Kataron; def Network: Effect = axiom(); def Audit: Effect = axiom(); def proof9: Cacheable<Int> = auto_prove(); def proof10: Cacheable<Network> = auto_prove();"
        ),
        ["Unproven"; 2]
    );
}
#[test]
fn two_separate_rows_and_a_local_upper_bound_compose() {
    let s = "sub both<e: Effect, f: Effect>[e | f]($x: [e]() -> Int, $y: [f]() -> Int): Int { $x->(); $y->() }
        sub op[Network](): Int;
        sub run[Network | IO](): Int { both(\\&op, sub {say 42; 1}) }";
    passes(s);
    assert_eq!(codes(&s.replace("Network | IO", "IO")), ["EffectMismatch"]);
    passes(
        "sub higher<e: Effect>[IO | e]($f: [IO | e]() -> Int): Int { $f->() }
        sub f[IO](): Int { higher(sub { say 42; 1 }) }",
    );
    passes(
        "sub subeffect<e: Effect, f: Effect>[IO]($x: [e]() -> Int, $y: [f]() -> Int): Int where IsSubset<e, f> & IsSubset<f, IO>{$x->()}",
    );
}

#[test]
fn alias_write_invalidates_purity_and_replayed_certificates_after_catch() {
    let clean = r#"
def User: Type = +{ name: Str | Undef };
sub read_name($row: User, $fail: Int): Str {
    my $copy = +{ name => $row->{name} };
    eval { $copy->{name} = undef; die 'stop' if $fail; };
    return $row->{name} // '';
}
sub query[Pure]($user: User): Str { read_name($user, 1) }
"#;
    passes(clean);
    let mut w = workspace(clean);
    let mut state = w.snapshot();
    let proof: Certificates = w
        .analyze()
        .into_iter()
        .map(|(p, r)| (p, r.into_evidence()))
        .collect();
    let changed = clean.replace("+{ name => $row->{name} }", "$row");
    for (source, valid) in [(changed.as_str(), false), (clean, true)] {
        w.insert("app.pl", source.into());
        state.update(&w, "app.pl");
        assert_eq!(state.reports(), &w.analyze());
        let issues = state.reports()["app.pl"].issues();
        assert_eq!(issues.is_empty(), valid, "{issues:?}");
        if !valid {
            assert!(
                issues
                    .iter()
                    .any(|i| i.code == "EffectMismatch" && i.message.contains("State"))
            );
        }
        let replay = w.verify_sources(&proof).unwrap();
        assert_eq!(replay["app.pl"].issues().is_empty(), valid);
    }
}
