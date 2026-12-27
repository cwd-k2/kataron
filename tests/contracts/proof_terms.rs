use kataron::{Certificates, Workspace};

const LOGIC: &str = include_str!("../../example/proofs/logic.pl");

fn app(src: &str) -> Workspace {
    let mut w = Workspace::default();
    w.insert("logic.pl", src.into());
    w
}
fn assert_bad(src: &str, reason: &str) {
    let r = app(src).analyze();
    let issues = &r["logic.pl"].issues();
    assert!(
        issues
            .iter()
            .any(|i| i.code == "InvalidType" && i.message.contains(reason)),
        "{src}\n{issues:?}"
    );
}

#[test]
fn higher_order_introduction_elimination_and_scope() {
    let r = app(LOGIC).analyze();
    assert!(
        r["logic.pl"].issues().is_empty(),
        "{:?}",
        r["logic.pl"].issues()
    );
    for (a, b, reason) in [
        (
            "$h->($g->($f->($x)))",
            "$h->($f->($g->($x)))",
            "proof type mismatch",
        ),
        ("$f->($x, $g->($x))", "$f->($x)", "proof argument count"),
        ("$k->($y, $x)", "$k->($x, $y)", "proof type mismatch"),
        ("$f->($x)->($k)", "$f->($x)", "proof type mismatch"),
        ("$f->($f->($x))", "$f->($unknown)", "unbound proof variable"),
    ] {
        let bad = LOGIC.replace(a, b);
        assert_ne!(bad, LOGIC);
        assert_bad(&bad, reason);
    }
    assert_bad(
        "def bad<P: Prop>: (P) -> P = sub ($x) { $x };",
        "outside the proof language",
    );
    assert_bad(
        "def bad<P: Prop>: (P) -> ((P) -> P) = def ($x) { sub ($y) { $y } };",
        "outside the proof language",
    );
    let shadow =
        "def inner<A: Prop,B: Prop>: (A) -> ((B) -> B) = def ($x) { def ($x) { (($x)) } };";
    assert!(app(shadow).analyze()["logic.pl"].issues().is_empty());
    assert_bad(
        &shadow.replace("(B) -> B", "(B) -> A"),
        "proof type mismatch",
    );
    assert_bad(
        "def bad<A: Prop,B: Prop>: (A,B) -> B = def ($x,$x) { $x };",
        "duplicate proof parameter",
    );
    for expr in ["die", "($x, $x)", "do { $x }", "print $x", "$x; $x", "$x++"] {
        assert_bad(
            &format!("def bad<A: Prop>: (A) -> A = def ($x) {{ {expr} }};"),
            "outside the proof language",
        );
    }
}

#[test]
fn every_chain_of_four_implications_has_one_well_typed_order() {
    // Exhaust all 4^4 applications, allowing repetition.
    let mut accepted = Vec::new();
    for mut code in 0..256 {
        let mut term = "$x".to_string();
        let mut order = String::new();
        for _ in 0..4 {
            let f = ['f', 'g', 'h', 'k'][code % 4];
            code /= 4;
            term = format!("${f}->({term})");
            order.push(f);
        }
        let src = format!(
            r#"def chain<A: Prop,B: Prop,C: Prop,D: Prop,E: Prop>:
            ((A) -> B,(B) -> C,(C) -> D,(D) -> E,A) -> E
            = def ($f,$g,$h,$k,$x) {{ {term} }};"#
        );
        let reports = app(&src).analyze();
        let issues = &reports["logic.pl"].issues();
        if issues.is_empty() {
            accepted.push(order)
        } else {
            assert!(
                issues
                    .iter()
                    .all(|d| d.code == "InvalidType" && d.message.contains("proof type mismatch")),
                "{order}: {issues:?}"
            )
        }
    }
    assert_eq!(accepted, ["fghk"]);
}

#[test]
fn recursive_proofs_are_scoped_and_tampering_fails_at_every_step() {
    let w = app(LOGIC);
    let certs: Certificates = w
        .analyze()
        .into_iter()
        .map(|(f, r)| (f, r.into_evidence()))
        .collect();
    let certs: Certificates = serde_json::from_slice(&serde_json::to_vec(&certs).unwrap()).unwrap();
    let proofs = &certs["logic.pl"];
    assert_eq!(proofs.len(), 5);
    assert!(
        w.verify_sources(&certs).unwrap()["logic.pl"]
            .issues()
            .is_empty()
    );
    for (i, p) in proofs.iter().enumerate() {
        assert!(!p.steps.is_empty());
        for (j, step) in p.steps.iter().enumerate() {
            assert!(step.premises.iter().all(|&k| k < j));
            let mut altered = certs.clone();
            altered.get_mut("logic.pl").unwrap()[i].steps[j].judgment[0] = "invented".into();
            let r = w.verify_sources(&altered).unwrap();
            assert!(
                r["logic.pl"]
                    .issues()
                    .iter()
                    .any(|d| d.code == "InvalidProof" && d.span == p.span),
                "obligation {i} step {j}"
            );
        }
    }
    // Bool inside the nested implication cannot escape to a sibling or
    // to the outer context.
    for wrong in [
        LOGIC.replace("impl TreeOK<Int> = axiom();", ""),
        LOGIC.replace("Implies<TreeOK<Bool>", "Implies<TreeOK<Str>"),
        LOGIC.replace("TreeOK<Int> & TreeOK<Str>", "TreeOK<Int> & TreeOK<Bool>"),
        LOGIC.replace("[Pure](", "[IO | Exn]("),
        format!("{LOGIC}\ndef leak: TreeOK<Bool> = auto_prove();"),
    ] {
        let changed = app(&wrong);
        assert!(
            changed.analyze()["logic.pl"]
                .issues()
                .iter()
                .any(|d| d.code == "Unproven"),
            "{wrong}"
        );
        assert!(
            !changed.verify_sources(&certs).unwrap()["logic.pl"]
                .issues()
                .is_empty()
        );
    }
}

#[test]
fn named_static_proofs_share_the_lexical_checker() {
    let good = "def apply<P: Prop,Q: Prop>($f: (P) -> Q, $p: P): Q { $f->($p) }";
    assert!(app(good).analyze()["logic.pl"].issues().is_empty());
    assert_bad(&good.replace("): Q", "): P"), "proof type mismatch");
    assert_bad(
        &good.replace("$f->($p)", "die"),
        "outside the proof language",
    );
}
