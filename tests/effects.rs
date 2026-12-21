use kataron::{
    Certificates, Workspace,
    rules::{Rules, Term},
};
const MANIFEST: &[u8] = include_bytes!("../kataron.rules.json");
const EXAMPLE: &str = include_str!("../example/extension/effects.pl");

fn workspace(src: &str) -> Workspace {
    let mut w = Workspace::default();
    w.set_rules(Rules::parse([MANIFEST]).unwrap());
    w.insert("app.pl", src.to_owned());
    w
}
fn codes(src: &str) -> Vec<&'static str> {
    workspace(src).analyze()["app.pl"]
        .issues
        .iter()
        .map(|x| x.code)
        .collect()
}
fn passes(src: &str) {
    let r = workspace(src).analyze();
    assert!(
        r["app.pl"].issues.is_empty(),
        "{src} {:?}",
        r["app.pl"].issues
    );
}

#[test]
fn inclusion_is_structural_and_policies_are_project_propositions() {
    passes(
        "BEGIN { prove '![] <: ![IO]'; prove '![IO, Exn] <: ![Exn, IO]'; prove 'Offline(![])'; }",
    );
    assert_eq!(
        codes("BEGIN { prove '![IO] <: ![]'; prove 'Offline(![Network])'; }"),
        ["Unproven"; 2]
    );
    assert_eq!(codes("BEGIN { prove '!e <: ![IO]' }"), ["InvalidClaim"]);
    passes("sub run :T(f -> Int ![] where f <: (-> Int ![])) ($f) { $f->() } run(sub {42});");
}
#[test]
fn effects_are_instantiated_at_each_call_and_propagate_across_functions() {
    let apply = "sub apply :T(a, (a -> b !e) -> b !e) ($x,$f) { $f->($x) }";
    let src = format!(
        "{apply}
        sub pure :T(-> Int ![]) () {{apply(1,sub ($x){{$x}})}}
        sub noisy :T(-> Int ![IO]) () {{apply(1,sub ($x){{say $x; $x}})}}
        sub wrap :T((Int -> Int !e) -> Int ![IO, ..e]) ($f) {{ say 'call'; apply(1,$f) }}"
    );
    passes(&src);
    assert_eq!(
        codes(&src.replace("Int ![IO])", "Int ![])")),
        ["EffectMismatch"]
    );
    let missing = format!("{apply} sub unknown :T(Int -> Int); apply(1,\\&unknown);");
    assert!(codes(&missing).contains(&"Unproven"));
}
#[test]
fn repeated_variables_accumulate_effects_and_bounds_do_not_leak() {
    let src = "sub both :T((-> Int !e), (-> Int !e) -> Int !e) ($f,$g) { $f->(); $g->() }
        sub task :T(-> Int ![Network]);
        sub wrapper :T(-> Int ![Network, IO]) () { both(sub {say 1;1}, \\&task) }";
    passes(src);
    assert_eq!(
        codes(&src.replace("[Network, IO]", "[Network]")),
        ["EffectMismatch"]
    );
    let bound = "sub limited :T((-> Int !e) -> Int ![IO] where !e <: ![IO]) ($f) { $f->() }
        limited(sub {say 'ok'; 1});";
    passes(bound);
    assert_eq!(
        codes(&bound.replace(" where !e <: ![IO]", "")),
        ["EffectMismatch"]
    );
    assert_eq!(
        codes(&format!(
            "{bound} sub task :T(-> Int ![Network]); limited(\\&task);"
        )),
        ["Unproven"]
    );
    assert_eq!(
        codes(
            "sub cycle :T((-> Int !e), (-> Int !f) -> Int ![] where !e <: !f, !f <: !e) ($x,$y) {$x->()}"
        ),
        ["EffectMismatch"]
    );
}
#[test]
fn perl_effect_rules_can_inspect_callbacks_but_not_forge_observations() {
    let source = "sub consume :T((-> Int !e) -> Int ![]) ($f) { 1 }
                sub caller :T(-> Int ![]) () {consume(sub {say 1; 42})}";
    passes(source);
    let extra=br#"{"version":2,"rules":[{"name":"notify","head":["emits","Audit"],"body":[["call","main::consume"],["callback_effect","0","IO"]]}]}"#;
    let mut w = workspace(source);
    w.set_rules(Rules::parse([MANIFEST, extra]).unwrap());
    assert!(
        w.analyze()["app.pl"]
            .issues
            .iter()
            .any(|i| i.code == "EffectMismatch")
    );
    let mut missing = workspace(source);
    missing.set_rules(Rules::parse([extra.as_slice()]).unwrap());
    assert!(
        missing.analyze()["app.pl"]
            .issues
            .iter()
            .any(|i| i.code == "InvalidDerivation")
    );
    for name in ["callback_effect", "callback_row", "<:"] {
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
        .map(|(k, r)| (k, r.evidence))
        .collect();
    let xs = &proof["app.pl"];
    assert!(
        xs.iter()
            .any(|x| x.goal.contains("remote ![Audit, Network]"))
    );
    let verify = |p: &Certificates| w.verify_sources(p).unwrap()["app.pl"].issues.is_empty();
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
            .issues
            .is_empty()
    );
    assert!(
        codes(&EXAMPLE.replace("Int ![Audit, Network]", "Int ![Network]"))
            .contains(&"EffectMismatch")
    );
    assert!(
        codes(&EXAMPLE.replace("local_only(sub { apply", "local_only(sub { say 1; apply"))
            .contains(&"Unproven")
    );
}
#[test]
fn open_rows_preserve_tails_and_reject_fabrication() {
    let keep = "sub keep :T({id: Int, ..r} -> {id: Int, ..r}) ($row) { $row }";
    let src = format!(
        "{keep} my %row=(id=>1,name=>'x'); my $v=keep(\\%row); my $s :T(Str)=$v->{{name}};"
    );
    passes(&src);
    assert_eq!(codes(&src.replace(":T(Str)", ":T(Int)")), ["TypeMismatch"]);
    assert_eq!(
        codes(&keep.replace("{ $row }", "{ +{id=>1} }")),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes(&format!("{keep} keep({{name=>'x'}});")),
        ["MissingField"]
    );
    assert_eq!(
        codes(&format!("{keep} keep({{id=>'bad'}});")),
        ["TypeMismatch"]
    );
    assert_eq!(
        codes(&format!(
            "{keep} my $v=keep({{id=>1,x=>2}}); $v->{{x}}='bad';"
        )),
        ["TypeMismatch"]
    );
    assert!(
        codes(
            "sub same :T({id: Int, ..r}, {id: Int, ..r} -> Int) ($x,$y){1}
       same({id=>1,a=>1},{id=>1,b=>1});"
        )
        .contains(&"RowMismatch")
    );
}

#[test]
fn effect_sets_are_distinct_from_types_and_function_inclusion_records_the_row() {
    let src =
        "BEGIN { prove 'Cacheable(![Audit])'; prove '(Int -> Int ![]) <: (Int -> Int ![IO])'; }";
    let r = workspace(src).analyze();
    assert!(r["app.pl"].issues.is_empty());
    let trace = &r["app.pl"].evidence[1].steps;
    assert!(
        trace
            .last()
            .unwrap()
            .premises
            .iter()
            .any(|&i| trace[i].rule.as_deref() == Some("effect inclusion"))
    );
    assert_eq!(
        codes("BEGIN { prove 'Cacheable(Int)'; prove 'Cacheable(![Network])' }"),
        ["Unproven"; 2]
    );
}
#[test]
fn two_separate_rows_and_a_local_upper_bound_compose() {
    let s = "sub both :T((-> Int !e), (-> Int !f) -> Int ![..e, ..f]) ($x,$y) { $x->(); $y->() }
        sub op :T(-> Int ![Network]);
        sub run :T(-> Int ![Network,IO]) () { both(\\&op, sub {say 42; 1}) }";
    passes(s);
    assert_eq!(codes(&s.replace("Network,IO", "IO")), ["EffectMismatch"]);
    passes(
        "sub higher :T((-> Int ![IO, ..e]) -> Int ![IO, ..e]) ($f) { $f->() }
        sub f :T(-> Int ![IO]) () { higher(sub { say 42; 1 }) }",
    );
    passes(
        "sub subeffect :T((-> Int !e), (-> Int !f) -> Int ![IO] where !e <: !f, !f <: ![IO]) ($x,$y){$x->()}",
    );
}
