use super::compare;
use kataron::Workspace;

#[test]
fn callback_evidence_is_lexical_and_reversible() {
    let mut w = Workspace::default();
    let mut snapshot = w.snapshot();
    for (import, block, ty, errors) in [
        (true, "$_ > 0", "Int", 1),
        (true, "$_='bad'; return 1", "Int | Str", 2),
        // An unresolved call can also mutate its array argument.
        (false, "$_ > 0", "Unchecked", 1),
        (true, "$_ > 0", "Int", 1),
    ] {
        let prefix = if import {
            "use List::Util qw(first);"
        } else {
            ""
        };
        w.insert("app.pl",format!("{prefix} my @xs=(1,2); my $found=first {{ {block} }} @xs; my $n=$xs[0]; my $checked:Int=$n; my $unrelated:Int='wrong';"));
        snapshot.update(&w, "app.pl");
        compare(&w, &snapshot, &["app.pl"]);
        let r = &snapshot.reports()["app.pl"];
        let inferred = |name: &str| {
            r.symbols()
                .iter()
                .find(|s| s.declaration && s.name == name)
                .unwrap()
                .notation()
        };
        assert_eq!(inferred("$n"), ty);
        assert_eq!(inferred("$found").contains("Unchecked"), !import);
        assert_eq!(
            r.issues()
                .iter()
                .filter(|d| d.code == "TypeMismatch")
                .count(),
            errors,
            "{:?}",
            r.issues()
        );
    }
}

#[test]
fn changed_premises_cannot_reuse_an_old_judgment() {
    // Each family goes through a valid program, a counterexample, missing
    // evidence and repair. Keep a separate definite error in every revision.
    let mut w = Workspace::default();
    let mut s = w.snapshot();
    for (template, good, bad, absent, invalid_code, missing_code) in [
        (
            "my $n:Int=VALUE; my $copy:Int=$n;",
            "42",
            "'no'",
            "external()",
            "TypeMismatch",
            "Unchecked",
        ),
        (
            "sub id<a: Type>($v:a):a { $v } my $xs:ArrayRef<Int>=[1]; my $r:ArrayRef<Num>=id(VALUE);",
            "my_fresh()",
            "$xs",
            "external()",
            "TypeMismatch",
            "Unchecked",
        ),
        (
            "use List::Util qw(any); sub p[Pure]() { my $ok=any { VALUE } (1,2); 1 }",
            "1",
            "print 1",
            "external()",
            "EffectMismatch",
            "Unproven",
        ),
        (
            "VALUE def result: IsSubtype<Cost, Num> = auto_prove();",
            "def Cost: Type=Int;",
            "def Cost: Type=Str;",
            "",
            "Unproven",
            "InvalidType",
        ),
    ] {
        for (value, expected) in [
            (good, None),
            (bad, Some(invalid_code)),
            (absent, Some(missing_code)),
            (good, None),
        ] {
            let code = template.replace("VALUE", value);
            w.insert(
                "main.pl",
                format!("sub my_fresh():ArrayRef<Num> {{ [1] }} {code}\nmy $unrelated:Int='bad';"),
            );
            s.update(&w, "main.pl");
            compare(&w, &s, &["main.pl"]);
            let r = &s.reports()["main.pl"];
            let mut codes: Vec<_> = r.issues().iter().map(|d| d.code).collect();
            assert_eq!(
                codes.pop(),
                Some("TypeMismatch"),
                "{code}: {:?}",
                r.issues()
            );
            if let Some(expected) = expected {
                assert!(codes.contains(&expected), "{code}: {:?}", r.issues());
            } else {
                assert!(codes.is_empty(), "{code}: {:?}", r.issues());
            }
        }
    }
}

#[test]
fn pending_and_discharged_proofs_have_predicate_dependencies() {
    let mut w = Workspace::default();
    w.insert("client", "def proof: Printable<Int> = auto_prove();".into());
    w.insert("other", "def proof: Other<Int> = auto_prove();".into());
    w.insert("plain", "my $a:Int=42;".into());
    let mut s = w.snapshot();
    for body in [
        "impl Printable<Int> = axiom();",
        "impl Printable<Str> = axiom();",
        "",
        "impl Printable<Int> = axiom();",
    ] {
        w.insert("axioms", body.into());
        s.update(&w, "axioms");
        compare(&w, &s, &["client", "axioms"]);
        assert_eq!(
            s.reports()["client"].issues().is_empty(),
            body.contains("<Int>")
        );
    }
}

#[test]
fn rule_manifest_change_rechecks_dependent_predicates_and_replays_proofs() {
    use kataron::rules::Rules;
    let mut w = Workspace::default();
    w.insert("client", "def proof: Printable<Int> = auto_prove();".into());
    w.insert("other", "def proof: Other<Int> = auto_prove();".into());
    w.insert("plain", "my $a:Int=42;".into());
    let mut s = w.snapshot();
    for t in ["Int", "Str", "Int"] {
        let rule = format!(
            r#"{{"version":2,"rules":[{{"name":"fact","head":["Allowed","{t}"],"body":[]}},{{"name":"derive","head":["Printable","?t"],"body":[["Allowed","?t"]]}}]}}"#
        );
        w.set_rules(Rules::parse([rule.as_bytes()]).unwrap());
        s.update(&w, "rules.json");
        compare(&w, &s, &["client"]);
        assert_eq!(s.reports()["client"].issues().is_empty(), t == "Int");
    }
}

#[test]
fn batch_invalidation_merges_unrelated_dispatch_and_proof_roots() {
    let mut ws = Workspace::default();
    ws.insert("base", "package Base; sub cost { 7 }".into());
    ws.insert("child", "package Item; use parent 'Base';".into());
    ws.insert("usage", "my $n: Int=Item->cost;".into());
    ws.insert("proof", "def proof: Printable<Int> = auto_prove();".into());
    ws.insert("fact", "impl Printable<Int> = axiom();".into());
    ws.insert(
        "other",
        "package Unrelated; sub cost { 'unrelated' }".into(),
    );
    let mut s = ws.snapshot();
    for broken in [true, false] {
        if broken {
            ws.docs.remove("base");
            ws.insert("new", "package Replacement; sub cost { 'bad' }".into());
            ws.insert("child", "package Item; use parent 'Replacement';".into());
            ws.insert("fact", "impl Printable<Str> = axiom();".into());
        } else {
            ws.docs.remove("new");
            ws.insert("base", "package Base; sub cost { 7 }".into());
            ws.insert("child", "package Item; use parent 'Base';".into());
            ws.insert("fact", "impl Printable<Int> = axiom();".into());
        }
        // Reopened file with unchanged bytes, as after a watcher rescan.
        ws.insert(
            "other",
            "package Unrelated; sub cost { 'unrelated' }".into(),
        );
        s.refresh(&ws);
        assert_eq!(s.reports(), &ws.analyze());
        assert!(!s.rechecked().contains("other"));
        for key in ["proof", "usage"] {
            assert!(s.rechecked().contains(key));
            assert_eq!(!s.reports()[key].issues().is_empty(), broken);
        }
    }
    s.refresh(&ws);
    assert!(s.rechecked().is_empty());
    assert_eq!(s.reports(), &ws.analyze());
}

#[test]
fn same_string_signature_can_lose_numeric_evidence() {
    let mut w = kataron::Workspace::default();
    w.insert("cost.pm", "package Cost; sub rate { '1.25' }".into());
    w.insert("bill.pl", "my $total=Cost::rate() * 3;".into());
    w.insert("other.pm", "package Other; sub v {42}".into());
    let mut state = w.snapshot();
    assert!(state.reports()["bill.pl"].issues().is_empty());
    for (value, bad) in [("free", true), ("1.25", false)] {
        w.insert("cost.pm", format!("package Cost; sub rate {{ '{value}' }}"));
        state.update(&w, "cost.pm");
        assert_eq!(state.reports(), &w.analyze());
        assert!(!state.rechecked().contains("other.pm"));
        assert_eq!(
            state.reports()["bill.pl"]
                .issues()
                .iter()
                .any(|d| d.code == "TypeMismatch"),
            bad
        );
    }
}

#[test]
fn same_signature_record_edits_invalidate_callers() {
    let mut w = Workspace::default();
    let body = |key: &str| format!("package Cart; sub cost {{ my $o=shift; $o->{{{key}}} * 2 }}");
    w.insert("Cart.pm", body("price"));
    w.insert("app.pl", "my $n = Cart::cost(+{price=>42});".into());
    w.insert("other.pl", "my $x = 42;".into());
    let mut s = w.snapshot();
    assert!(s.reports()["app.pl"].issues().is_empty());
    for key in ["quantity", "price"] {
        w.insert("Cart.pm", body(key));
        s.update(&w, "Cart.pm");
        compare(&w, &s, &["Cart.pm", "app.pl"]);
        assert_eq!(
            s.reports()["app.pl"].issues().len(),
            usize::from(key == "quantity")
        );
    }
}

#[test]
fn edited_field_predicate_changes_the_caller_without_changing_the_signature() {
    let mut w = Workspace::default();
    let body = |test: &str| {
        format!(
            "package Price; sub cost {{ my $o=shift; return 0 unless {test} $o->{{n}}; $o->{{n}} * 2 }}"
        )
    };
    w.insert("Price.pm", body("defined"));
    w.insert("app.pl", "my $n = Price::cost(+{n=>undef});".into());
    w.insert("other.pl", "my $x=1;".into());
    let mut s = w.snapshot();
    for test in ["exists", "defined"] {
        w.insert("Price.pm", body(test));
        s.update(&w, "Price.pm");
        compare(&w, &s, &["Price.pm", "app.pl"]);
        assert_eq!(
            s.reports()["app.pl"].issues().len(),
            usize::from(test == "exists")
        );
    }
}

#[test]
fn selected_proof_rules_are_package_local_and_rechecked_on_edit() {
    let mut w = Workspace::default();
    let facts = r#"package Facts;
our @EXPORT_OK = qw(print_int read_int);
def print_int: Rule = rule(['Printable','Int']);
def read_int: Rule = rule(['Readable','Int']);
def private_int: Rule = rule(['Secret','Int']);
"#;
    w.insert("Facts.pt", facts.into());
    w.insert(
        "client.pl",
        r#"package Client;
use Facts qw(print_int);
def a: Printable<Int> = auto_prove();
def b: Readable<Int> = auto_prove();
def c: Secret<Int> = auto_prove();
package Other;
use Facts qw(read_int);
def d: Readable<Int> = auto_prove();
def e: Printable<Int> = auto_prove();
"#
        .into(),
    );
    w.insert(
        "neighbor.pl",
        "def p: Printable<Int> = auto_prove();".into(),
    );
    w.insert(
        "reader.pl",
        "use Facts qw(read_int); def p: Readable<Int> = auto_prove();".into(),
    );
    let mut s = w.snapshot();
    let r = s.reports();
    assert!(
        r["Facts.pt"].issues().is_empty(),
        "{:?}",
        r["Facts.pt"].issues()
    );
    assert_eq!(
        r["client.pl"].issues().len(),
        3,
        "{:?}",
        r["client.pl"].issues()
    );
    assert_eq!(r["client.pl"].evidence().len(), 2);
    assert_eq!(r["neighbor.pl"].issues()[0].code, "Unproven");
    assert!(r["reader.pl"].issues().is_empty());
    for item in ["Str", "Int"] {
        w.insert(
            "Facts.pt",
            facts.replace("'Printable','Int'", &format!("'Printable','{item}'")),
        );
        s.update(&w, "Facts.pt");
        compare(&w, &s, &["Facts.pt", "client.pl"]);
        assert_eq!(
            s.reports()["client.pl"].evidence().len(),
            if item == "Int" { 2 } else { 1 }
        );
    }
}

#[test]
fn proof_replay_uses_the_current_imports_and_tracks_external_premises() {
    let mut w = Workspace::default();
    w.insert(
        "Rules.pt",
        r#"package Rules;
our @EXPORT_OK = qw(allow deny);
def allow: Rule = rule(['Visible', '?x'], ['Allowed', '?x']);
def deny: Rule = rule(['Hidden', '?x'], ['Allowed', '?x']);
"#
        .into(),
    );
    let src = "use Rules qw(allow); def proof: Visible<Int> = auto_prove();";
    w.insert("a.pl", src.into());
    w.insert("base.pl", "impl Allowed<Int> = axiom();".into());
    w.insert(
        "other.pl",
        "def Other: Rule = rule(['recognize'], ['call','Local::other']);".into(),
    );
    let mut s = w.snapshot();
    assert!(
        s.reports()["a.pl"].issues().is_empty(),
        "{:?}",
        s.reports()["a.pl"].issues()
    );
    let proofs = s
        .reports()
        .iter()
        .map(|(path, r)| (path.clone(), r.evidence().to_vec()))
        .collect();
    assert!(
        w.verify_sources(&proofs).unwrap()["a.pl"]
            .issues()
            .is_empty()
    );
    w.insert("base.pl", "impl Allowed<Str> = axiom();".into());
    s.update(&w, "base.pl");
    assert_eq!(s.reports(), &w.analyze());
    assert!(!s.rechecked().contains("other.pl"), "{:?}", s.rechecked());
    assert_eq!(s.reports()["a.pl"].issues()[0].code, "Unproven");
    w.insert("base.pl", "impl Allowed<Int> = axiom();".into());
    w.insert("a.pl", src.replace("allow", "deny "));
    assert_eq!(
        w.verify_sources(&proofs).unwrap()["a.pl"].issues()[0].code,
        "InvalidProof"
    );
}

#[test]
fn editing_a_static_function_does_not_recheck_unrelated_theories() {
    let mut w = Workspace::default();
    let module = "package Math; our @EXPORT_OK = qw(step); def step($x: Int): Int = $x + 1;";
    w.insert("Math.pt", module.into());
    w.insert("use.pl", "use Math qw(step); def A = step(5);".into());
    w.insert(
        "other.pl",
        "def r: Rule = rule(['Active', 'Str']); def p: Active<Str> = auto_prove();".into(),
    );
    let mut s = w.snapshot();
    w.insert("Math.pt", module.replace("+ 1", "+ 2"));
    s.update(&w, "Math.pt");
    compare(&w, &s, &["Math.pt", "use.pl"]);
}

#[test]
fn switching_equal_facts_invalidates_old_certificates_without_leaking_aliases() {
    let mut w = Workspace::default();
    for pkg in ["North", "South"] {
        w.insert(
            &format!("{pkg}.pt"),
            format!(
                "package {pkg}; our @EXPORT_OK = qw(allow); def allow = rule(['Allowed','Int']);"
            ),
        );
    }
    w.insert(
        "Public.pt",
        "package Public; use North qw(allow); our @EXPORT_OK = qw(allow);".into(),
    );
    let client = "package Client; use Public qw(allow); def keep($r: Rule) = $r; def copy = keep(allow); def ok: Allowed<Int> = auto_prove();";
    w.insert("client.pl", client.into());
    w.insert(
        "neighbor.pl",
        "use North (); def nope: Allowed<Int> = auto_prove();".into(),
    );
    let mut s = w.snapshot();
    let original = s.reports();
    assert_eq!(original["neighbor.pl"].issues()[0].code, "Unproven");
    assert!(original["client.pl"].issues().is_empty(), "{original:?}");
    assert_eq!(
        original["client.pl"].evidence()[0].steps[0].rule.as_deref(),
        Some("North::allow")
    );
    let proofs = original
        .iter()
        .map(|(p, r)| (p.clone(), r.evidence().to_vec()))
        .collect();
    assert!(
        w.verify_sources(&proofs).unwrap()["client.pl"]
            .issues()
            .is_empty()
    );
    for (pkg, expected) in [("South", "South::allow"), ("North", "North::allow")] {
        w.insert(
            "Public.pt",
            format!("package Public; use {pkg} qw(allow); our @EXPORT_OK = qw(allow);"),
        );
        s.update(&w, "Public.pt");
        assert_eq!(s.reports(), &w.analyze());
        assert_eq!(
            s.reports()["client.pl"].evidence()[0].steps[0]
                .rule
                .as_deref(),
            Some(expected)
        );
        let replay = w.verify_sources(&proofs).unwrap();
        if pkg == "South" {
            assert_eq!(replay["client.pl"].issues()[0].code, "InvalidProof");
        } else {
            assert!(replay["client.pl"].issues().is_empty());
        }
    }
}

#[test]
fn ambiguous_imports_grant_no_premises_but_qualified_bindings_select_both() {
    let mut w = Workspace::default();
    for (pkg, ty) in [("North", "Int"), ("South", "Str")] {
        w.insert(
            &format!("{pkg}.pt"),
            format!(
                "package {pkg}; our @EXPORT_OK = qw(allow); def allow = rule(['Allowed','{ty}']);"
            ),
        );
    }
    let obligations = "def x: Allowed<Int> = auto_prove(); def y: Allowed<Str> = auto_prove();";
    w.insert(
        "client.pl",
        format!(
            "use North (); use South (); def a = North::allow; def b = South::allow; {obligations}"
        ),
    );
    let reports = w.analyze();
    let client = &reports["client.pl"];
    assert!(client.issues().is_empty(), "{:?}", client.issues());
    let rules = client
        .evidence()
        .iter()
        .map(|e| e.steps[0].rule.as_deref())
        .collect::<Vec<_>>();
    assert_eq!(rules, [Some("North::allow"), Some("South::allow")]);
    let proofs = reports
        .iter()
        .map(|(p, r)| (p.clone(), r.evidence().to_vec()))
        .collect();
    assert!(
        w.verify_sources(&proofs).unwrap()["client.pl"]
            .issues()
            .is_empty()
    );
    for (a, b) in [("North", "South"), ("South", "North")] {
        w.insert(
            "client.pl",
            format!("use {a} qw(allow); use {b} qw(allow); {obligations}"),
        );
        let reports = w.analyze();
        let client = &reports["client.pl"];
        assert!(client.evidence().is_empty());
        let issues = client.issues().iter().map(|d| d.code).collect::<Vec<_>>();
        assert_eq!(issues, ["DuplicateDefinition", "Unproven", "Unproven"]);
    }
}
