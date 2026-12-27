use kataron::{Workspace, workspace::Snapshot};

fn compare(w: &Workspace, s: &Snapshot, expected: &[&str]) {
    assert_eq!(
        s.rechecked(),
        &expected
            .iter()
            .map(|p| p.to_string())
            .collect::<std::collections::BTreeSet<_>>()
    );
    let all = w.analyze();
    assert!(s.reports().keys().eq(all.keys()));
    for (path, r) in all {
        assert_eq!(s.reports()[&path], r, "{path}");
    }
}
#[test]
fn transitive_misses_and_obsolete_reads() {
    let mut w = Workspace::default();
    w.insert("leaf", "package A; sub other {1}".into());
    w.insert("middle", "package B; sub get { A::price() }".into());
    w.insert("client", "my $x: Int = B::get();".into());
    w.insert(
        "unrelated",
        "package C; sub price { 'A::price' } # B::get()".into(),
    );
    let mut s = w.snapshot();
    assert!(
        s.reports()["middle"]
            .issues()
            .iter()
            .any(|i| i.code == "Unchecked")
    );
    for body in ["'bad'", "1"] {
        w.insert("leaf", format!("package A; sub price {{ {body} }}"));
        s.update(&w, "leaf");
        compare(&w, &s, &["leaf", "middle", "client"]);
        assert_eq!(
            s.reports()["client"].issues().len(),
            usize::from(body != "1")
        );
    }
    w.insert("middle", "package B; sub get { 1 }".into());
    s.update(&w, "middle");
    w.docs.remove("leaf");
    s.update(&w, "leaf");
    compare(&w, &s, &["leaf"]);
}
#[test]
fn reexported_types_have_edges_without_calls() {
    let mut w = Workspace::default();
    w.insert(
        "a",
        "package A; our @EXPORT_OK=qw(Id); def Id: Type = Int;".into(),
    );
    w.insert(
        "b",
        "package B; use A 'Id'; our @EXPORT_OK=qw(Key); def Key: Type = Id;".into(),
    );
    w.insert("c", "use B qw(Key); my $n: Key = 4;".into());
    w.insert("d", "my $n = 'Id Key';".into());
    let mut s = w.snapshot();
    assert!(
        s.reports().values().all(|r| r.issues().is_empty()),
        "{:?}",
        s.reports()
    );
    w.insert(
        "a",
        "package A; our @EXPORT_OK=qw(Id); def Id: Type = Str;".into(),
    );
    s.update(&w, "a");
    compare(&w, &s, &["a", "b", "c"]);
    assert_eq!(s.reports()["c"].issues()[0].code, "TypeMismatch");
}
#[test]
fn inherited_lookup_depends_on_the_missing_override() {
    let mut w = Workspace::default();
    w.insert(
        "base",
        "package Base; sub label($self: Any): Int { 1 }".into(),
    );
    w.insert("sub", "package Child; use parent 'Base';".into());
    w.insert("other", "package Other; sub label { 1 }".into());
    w.insert("client", "my $i: Int = Child->label();".into());
    let mut s = w.snapshot();
    assert!(s.reports()["client"].issues().is_empty());
    for (method, errors) in [("sub label($self: Any): Str { 's' }", 1), ("", 0)] {
        w.insert("sub", format!("package Child; use parent 'Base'; {method}"));
        s.update(&w, "sub");
        compare(&w, &s, &["sub", "client"]);
        assert_eq!(s.reports()["client"].issues().len(), errors);
    }
    w.insert("sub", "package Child; use parent qw(Base Other);".into());
    s.update(&w, "sub");
    compare(&w, &s, &["sub", "client"]);
    assert!(s.reports()["client"].issues().is_empty());
    w.insert("sub", "package Child; our @ISA=parents();".into());
    s.update(&w, "sub");
    compare(&w, &s, &["sub", "client"]);
    assert_eq!(s.reports()["client"].issues()[0].code, "Unchecked");
}

#[test]
fn adding_and_removing_an_override_rechecks_external_receivers() {
    let mut w = Workspace::default();
    w.insert("source", "package HTTP::Request;".into());
    w.insert(
        "client",
        r#"
use HTTP::Request::Common qw(GET);
my $req=GET('https://example.test');
my $verb: Str = $req->method;
sub send_request { my $x=shift; $x->method }
send_request($req);
"#
        .into(),
    );
    let mut s = w.snapshot();
    assert!(s.reports()["client"].issues().is_empty());
    let client = &s.reports()["client"];
    assert!(
        client
            .symbols()
            .iter()
            .any(|s| client.dispatch_at(s.span.start).is_some())
    );
    assert!(
        client
            .symbols()
            .iter()
            .any(|s| client.requirements_at(s.span.start).is_some())
    );
    for (member, expected) in [("sub method($self: Any): Int {1}", 1), ("", 0)] {
        w.insert("source", format!("package HTTP::Request; {member}"));
        s.update(&w, "source");
        compare(&w, &s, &["source", "client"]);
        let issues = &s.reports()["client"].issues();
        assert_eq!(issues.len(), expected, "{issues:?}");
        assert!(issues.iter().all(|d| d.code == "TypeMismatch"));
    }
}

#[test]
fn projected_member_result_tracks_edits_even_if_the_wrapper_signature_is_open() {
    let mut w = Workspace::default();
    w.insert(
        "model",
        "package Product; sub new {bless {},shift} sub price {42}".into(),
    );
    w.insert(
        "service",
        "package Service; sub amount {my $p=shift; $p->price}".into(),
    );
    w.insert("client", "my $x: Int=Service::amount(Product->new);".into());
    let mut s = w.snapshot();
    assert!(
        s.reports()["client"].issues().is_empty(),
        "{:?}",
        s.reports()["client"].issues()
    );
    for body in ["'quote'", "1"] {
        w.insert(
            "model",
            format!("package Product; sub new {{bless {{}},shift}} sub price {{{body}}}"),
        );
        s.update(&w, "model");
        compare(&w, &s, &["model", "client"]);
        assert_eq!(
            s.reports()["client"].issues().len(),
            usize::from(body != "1")
        );
    }
}

#[test]
fn changing_only_mro_rechecks_consumers() {
    let mut w = Workspace::default();
    w.insert("parents","package A; sub amount { 'str' } package B; use parent 'A'; package C; use parent 'A'; sub amount { 2 }".into());
    w.insert(
        "policy",
        "package D; use parent qw(B C); use mro 'dfs';".into(),
    );
    w.insert("client", "my $v: Int = D->amount;".into());
    let mut s = w.snapshot();
    assert_eq!(s.reports()["client"].issues().len(), 1);
    w.insert(
        "policy",
        "package D; use parent qw(B C); use mro 'c3';".into(),
    );
    s.update(&w, "policy");
    compare(&w, &s, &["policy", "client"]);
    assert!(s.reports()["client"].issues().is_empty());
}

#[test]
fn a_staged_edit_cannot_reuse_a_different_revision() {
    let mut w = Workspace::default();
    w.insert("a", "package A; sub value { 1 }".into());
    w.insert("b", "my $n: Int = A::value();".into());
    w.insert("c", "1;".into());
    let mut s = w.snapshot();
    let offset = w.docs["a"].text.find('1').unwrap();
    w.docs
        .get_mut("a")
        .unwrap()
        .replace(offset..offset + 1, "'wrong'");
    w.insert("c", "2;".into());
    assert_eq!(s.workspace().docs["a"].text, "package A; sub value { 1 }");
    assert!(s.reports()["b"].issues().is_empty());
    assert!(!s.update(&w, "c"));
    compare(&w, &s, &["a", "b", "c"]);
    assert_eq!(s.reports()["b"].issues()[0].code, "TypeMismatch");
    w.docs.remove("a");
    w.insert("d", "1;".into());
    assert!(!s.update(&w, "d"));
    compare(&w, &s, &["b", "d"]);
    assert!(!s.workspace().docs.contains_key("a"));
}

#[test]
fn explicit_contracts_survive_inference_and_invalid_interfaces_share_valid_inputs() {
    use kataron::types::Ty;
    let mut w = Workspace::default();
    let code = "use Kataron; sub cost($qty: Int) { $qty + 1 } my $amount: Int = cost(2);";
    w.insert("client.pl", code.into());
    w.insert("Bad.pt", "package Bad; die 'not a declaration';".into());
    let (reports, ()) = w.analyze_with(|view| {
        let path = "client.pl";
        assert!(view.docs[path].same_revision(&w.docs[path]));
        assert!(view.docs["Bad.pt"].text.is_empty());
        let annotations = view.annotations(path);
        let sig = annotations
            .signature(code.find("sub cost").unwrap())
            .unwrap();
        assert_eq!(sig.args, [Ty::Int]);
        assert_eq!(sig.ret, Ty::Unknown);
        assert_eq!(view.routines(path).next().unwrap().signature.ret, Ty::Int);
        assert_eq!(
            annotations.variable(code.find("$amount").unwrap()).unwrap(),
            Ty::Int
        );
    });
    assert!(reports["client.pl"].issues().is_empty());
    assert!(!reports["Bad.pt"].issues().is_empty());
    assert!(w.snapshot().workspace().docs["Bad.pt"].same_revision(&w.docs["Bad.pt"]));
}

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
fn editing_only_the_guard_invalidates_call_results() {
    let mut w = Workspace::default();
    let code =
        |op: &str| format!("package Label; sub text {{ my ($v)=@_; return unless {op}; 'label' }}");
    w.insert("model", code("defined $v"));
    w.insert("client", "my $s: Str=Label::text(0);".into());
    let mut s = w.snapshot();
    assert!(s.reports()["client"].issues().is_empty());
    for op in ["$v", "defined $v"] {
        w.insert("model", code(op));
        s.update(&w, "model");
        compare(&w, &s, &["model", "client"]);
        assert_eq!(
            s.reports()["client"].issues().len(),
            usize::from(op == "$v")
        );
    }
}

#[test]
fn guard_only_edits_cross_a_reordered_wrapper_without_rechecking_unrelated_code() {
    let mut w = Workspace::default();
    let model = |condition: &str| {
        format!("package Catalog; sub find {{ my ($id)=@_; return unless {condition}; 'book' }}")
    };
    w.insert("Catalog.pm", model("defined $id"));
    w.insert(
        "Adapter.pm",
        "package Adapter; sub lookup { my ($tag,$id)=@_; return Catalog::find($id) }".into(),
    );
    w.insert(
        "reader.pl",
        "my $title: Str=Adapter::lookup('id',0); my $bad: Int='bad';".into(),
    );
    w.insert("other.pl", "my $unrelated=1;".into());
    let mut s = w.snapshot();
    assert_eq!(s.reports()["reader.pl"].issues().len(), 1);
    for condition in ["$id", "defined $id"] {
        w.insert("Catalog.pm", model(condition));
        s.update(&w, "Catalog.pm");
        compare(&w, &s, &["Catalog.pm", "Adapter.pm", "reader.pl"]);
        assert_eq!(
            s.reports()["reader.pl"].issues().len(),
            if condition == "$id" { 2 } else { 1 }
        );
    }
}

#[test]
fn changing_text_use_alone_invalidates_a_forwarded_observation() {
    let mut w = Workspace::default();
    let parser = |value: &str| {
        format!("package Parser; sub read_row {{ my ($s)=@_; my @p=split /,/, {value}; return 1 }}")
    };
    w.insert("Parser.pm", parser("$s"));
    w.insert(
        "Bridge.pm",
        "package Bridge; sub process { my ($tag,$input)=@_; Parser::read_row($input) }".into(),
    );
    w.insert(
        "main.pl",
        "my $ok=Bridge::process(0,[]); my $bad: Int='bad';".into(),
    );
    w.insert("other.pl", "my $x=42;".into());
    let mut s = w.snapshot();
    assert_eq!(s.reports()["main.pl"].issues().len(), 2);
    for value in ["\"$s\"", "$s"] {
        w.insert("Parser.pm", parser(value));
        s.update(&w, "Parser.pm");
        compare(&w, &s, &["Parser.pm", "Bridge.pm", "main.pl"]);
        let issues = s.reports()["main.pl"].issues();
        assert_eq!(issues.len(), if value == "$s" { 2 } else { 1 });
        assert_eq!(issues.last().unwrap().code, "TypeMismatch");
    }
}

#[test]
fn a_whole_argument_forwarder_tracks_contract_changes_and_removal() {
    let mut w = Workspace::default();
    let boundary = |arg: &str| format!("package Input; sub accept($ctx, $key{arg}) {{ 1 }}");
    w.insert("Input.pm", boundary(": Str"));
    w.insert(
        "Forward.pm",
        "package Forward; sub send { return Input::accept(@_) }".into(),
    );
    w.insert(
        "client.pl",
        "my $ctx={}; Forward::send($ctx,'key'); Forward::send($ctx,[]); Forward::send($ctx,42);"
            .into(),
    );
    w.insert("independent.pl", "my $unchanged=1;".into());
    let mut s = w.snapshot();
    for arg in [": Str", ": Int", "", ": Str"] {
        w.insert("Input.pm", boundary(arg));
        s.update(&w, "Input.pm");
        let all = w.analyze();
        assert_eq!(s.reports(), &all);
        assert!(!s.rechecked().contains("independent.pl"));
        let issues = s.reports()["client.pl"].issues();
        if arg.is_empty() {
            assert!(issues.is_empty(), "{issues:?}");
        } else {
            assert_eq!(issues.len(), 2, "{issues:?}");
            assert!(issues.iter().all(|d| d.code == "TypeMismatch"
                && d.message.contains(&format!("expected {}", &arg[2..]))));
        }
    }
}

#[test]
fn package_layout_edits_wake_bless_and_callers_but_skip_unrelated_bodies() {
    let mut w = Workspace::default();
    let contract = "package Thing; def __PACKAGE__: Type { id: Int }";
    w.insert("Thing.pm", contract.into());
    w.insert("factory", "sub make { bless { id=>1 }, 'Thing' }".into());
    w.insert("client", "my $x=make();".into());
    w.insert("other", "my $text='Thing';".into());
    let mut s = w.snapshot();
    for ty in ["Str", "Int"] {
        w.insert("Thing.pm", contract.replace("Int", ty));
        s.update(&w, "Thing.pm");
        compare(&w, &s, &["Thing.pm", "factory", "client"]);
        assert_eq!(s.reports()["factory"].issues().is_empty(), ty == "Int");
    }
}

#[test]
fn identity_misses_and_role_requirements_track_removal_and_repair() {
    let mut w = Workspace::default();
    w.insert("client", "sub accept($x: Shop::Unit): Int {1}".into());
    w.insert("other", "my $s='Shop::Unit';".into());
    let mut snapshot = w.snapshot();
    for declaration in [
        "sub new($class): __CLASS__ { bless {}, $class }",
        "",
        "sub new($class): __CLASS__ { bless {}, $class }",
    ] {
        w.insert("unit", format!("package Shop::Unit; {declaration}"));
        snapshot.update(&w, "unit");
        compare(&w, &snapshot, &["client", "unit"]);
    }
    w.insert(
        "role",
        "package HasPrice; use Mouse::Role; requires 'price';".into(),
    );
    w.insert(
        "product",
        "package Product; use Mouse; with 'HasPrice';".into(),
    );
    let mut s = w.snapshot();
    assert!(
        s.reports()["product"]
            .issues()
            .iter()
            .any(|d| d.code == "MissingMethod")
    );
    for method in ["sub price($self): Int {1}", ""] {
        w.insert(
            "product",
            format!("package Product; use Mouse; with 'HasPrice'; {method}"),
        );
        s.update(&w, "product");
        assert_eq!(s.reports(), &w.analyze());
        assert_eq!(
            s.reports()["product"].issues().is_empty(),
            !method.is_empty()
        );
    }
}

#[test]
fn role_graph_add_remove_cycle_and_repair_match_cold_reports() {
    let mut w = Workspace::default();
    w.insert(
        "outer",
        "package Outer; use Mouse::Role; with 'Inner';".into(),
    );
    w.insert("model", "package Product; use Mouse; with 'Outer';".into());
    w.insert("client", "my $v:Int=Product->new->price;".into());
    w.insert(
        "independent",
        "package Independent; sub price { 42 }".into(),
    );
    let mut s = w.snapshot();
    for body in [
        Some("sub price($self): Int { 1 }"),
        Some("sub price($self): Str {'bad'}"),
        Some("with 'Outer';"),
        None,
        Some("sub price($self): Int { 3 }"),
    ] {
        if let Some(body) = body {
            w.insert("inner", format!("package Inner; use Mouse::Role; {body}"));
        } else {
            w.docs.remove("inner");
        }
        s.update(&w, "inner");
        assert!(!s.rechecked().contains("independent"));
        assert_eq!(s.reports(), &w.analyze());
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
fn batch_remembers_invalid_interface_text_and_deletes_old_exports() {
    let mut ws = Workspace::default();
    ws.insert("api.pt", String::new());
    ws.insert("app", "use Api; my $n:Int=Api::get();".into());
    ws.insert("other", "package Clean; sub ok { 1 }".into());
    let mut s = ws.snapshot();
    for body in [
        "package Api; BEGIN { die }",
        "package Api; sub get(): Int;",
        "package Api; sub get(): Str;",
        "",
    ] {
        ws.insert("api.pt", body.into());
        s.refresh(&ws);
        assert_eq!(s.reports(), &ws.analyze(), "{body}");
        assert!(!s.rechecked().contains("other"));
    }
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
fn replacing_an_inherited_wrapper_revokes_and_restores_result_evidence() {
    let mut w = Workspace::default();
    w.insert(
        "base",
        "package Base; use Moo; sub cost($self): Int {1} around 'cost' => sub { 3 };".into(),
    );
    w.insert("role", "package Cost; use Moo::Role;".into());
    w.insert(
        "model",
        "package Product; use Moo; extends 'Base'; with 'Cost';".into(),
    );
    w.insert("consumer", "my $v:Int=Product->new->cost;".into());
    w.insert("noise", "package Other; sub cost {0}".into());
    let mut state = w.snapshot();
    for own in [true, false, true] {
        let definition = if own {
            "sub cost($self): Int { 2 }"
        } else {
            ""
        };
        w.insert("role", format!("package Cost; use Moo::Role; {definition}"));
        state.update(&w, "role");
        assert_eq!(state.reports(), &w.analyze());
        assert!(!state.rechecked().contains("noise"));
        assert_eq!(state.reports()["consumer"].issues().is_empty(), own);
    }
}

#[test]
fn default_imports_follow_each_package_and_recover_after_misses() {
    let mut ws = Workspace::default();
    let module = |exports: &str| {
        format!(
            "package Other; sub id {{ 1 }} package Prices; use Exporter 'import'; {exports} sub cost(): Int {{ 2 }} sub label(): Str {{ 'x' }} 1;"
        )
    };
    ws.insert("price.pm", module(""));
    ws.insert("reader", "use Prices; sub total { cost() }".into());
    ws.insert(
        "nested",
        "package Store { use Prices; my $v: Str = cost(); }".into(),
    );
    ws.insert("client", "my $x: Int = total();".into());
    ws.insert("unrelated", "use Rates; sub standalone { 1 }".into());
    let mut state = ws.snapshot();
    for list in ["cost", "label", "cost", "", "cost"] {
        ws.insert("price.pm", module(&format!("our @EXPORT = qw({list});")));
        state.update(&ws, "price.pm");
        compare(&ws, &state, &["price.pm", "reader", "nested", "client"]);
        assert_eq!(
            state.reports()["nested"]
                .issues()
                .iter()
                .any(|d| d.code == "TypeMismatch"),
            list == "cost"
        );
    }
    ws.insert("price.pm", module(""));
    state.refresh(&ws);
    compare(&ws, &state, &["price.pm", "reader", "nested", "client"]);
}

#[test]
fn adding_a_wrapper_revokes_boolean_narrowing_and_repair_restores_it() {
    let mut ws = Workspace::default();
    ws.insert("Okay.pt", "package Okay; def __PACKAGE__: Type; def Yes: Type = Bool { $_ }; sub ready($self: __PACKAGE__): Yes; sub value($self: __PACKAGE__): Int;".into());
    ws.insert("Empty.pt", "package Empty; def __PACKAGE__: Type; def No: Type = Bool { !$_ }; sub ready($self: __PACKAGE__): No;".into());
    ws.insert(
        "reader",
        "sub read_it($r: Okay | Empty) { if ($r->ready) { my $v = $r->value; } }".into(),
    );
    ws.insert("noise", "sub value { 2 }".into());
    let mut state = ws.snapshot();
    assert!(state.reports().values().all(|r| r.issues().is_empty()));
    for modified in [true, false, true, false] {
        if modified {
            ws.insert(
                "wrapper",
                "package Empty; use Moo; around 'ready' => sub { !!1 };".into(),
            );
        } else {
            ws.docs.remove("wrapper");
        }
        state.update(&ws, "wrapper");
        assert_eq!(state.reports(), &ws.analyze());
        assert!(!state.rechecked().contains("noise"));
        let r = &state.reports()["reader"];
        assert_eq!(
            r.issues()
                .iter()
                .any(|d| d.message.contains("unresolved method value")),
            modified
        );
        let v = r
            .symbols()
            .iter()
            .find(|s| s.name == "$v" && s.declaration)
            .unwrap();
        assert_eq!(v.notation(), if modified { "Unchecked" } else { "Int" });
    }
}

#[test]
fn interpolation_tracks_inherited_overloads_overrides_and_modifiers() {
    let mut ws = Workspace::default();
    ws.insert(
        "Sink.pt",
        "package Sink; sub write_text[Pure]($item: Interpolated): Str;".into(),
    );
    ws.insert("Base.pt","package Base; def __PACKAGE__: Type; sub text[Pure]($s: __PACKAGE__, $o: Undef, $f: Str): Str;".into());
    ws.insert(
        "Child.pt",
        "package Child; def __PACKAGE__: Type; sub child[Pure](): __PACKAGE__;".into(),
    );
    ws.insert("family", "package Child; use parent 'Base';".into());
    ws.insert(
        "user",
        "sub show[Pure](): Str { Sink::write_text(Child::child()) }".into(),
    );
    ws.insert("unrelated", "sub text {42}".into());
    let mut s = ws.snapshot();
    assert!(!s.reports()["user"].issues().is_empty());
    let mapping = r#"package Base; use overload '""' => 'text';"#;
    for (source, valid) in [
        (mapping, true),
        (r#"package Base; use overload '""' => 'missing';"#, false),
        (mapping, true),
        (
            r#"package Base; use overload '""' => 'text'; package Child; use Moo; around 'text' => sub { 'x' };"#,
            false,
        ),
        (mapping, true),
        (
            r#"package Base; use overload '""' => 'text'; package Child; sub text { [] }"#,
            false,
        ),
        (mapping, true),
        ("", false),
        (mapping, true),
    ] {
        if source.is_empty() {
            ws.docs.remove("mapping");
        } else {
            ws.insert("mapping", source.into());
        }
        s.update(&ws, "mapping");
        assert_eq!(s.reports(), &ws.analyze(), "{source}");
        assert_eq!(
            s.reports()["user"].issues().is_empty(),
            valid,
            "{source} {:?}",
            s.reports()["user"].issues()
        );
        assert!(!s.rechecked().contains("unrelated"));
    }
}

#[test]
fn reopened_packages_combine_wrappers_and_do_not_retain_dynamic_results() {
    let mut w = Workspace::default();
    w.insert(
        "base",
        "package Item; use Moo; def __PACKAGE__: Type; sub price($self): Int {1}".into(),
    );
    w.insert(
        "z",
        "package Item; use Moo; before 'price' => sub {};".into(),
    );
    w.insert(
        "user",
        "sub bill($item: Item) {my $price=$item->price;}".into(),
    );
    w.insert("other", "sub price {1}".into());
    let mut s = w.snapshot();
    for (patch, known) in [
        ("around 'price' => sub {2};", false),
        ("after 'price' => sub {};", true),
        ("around $name => sub {2};", false),
        ("with $role;", false),
        ("", true),
    ] {
        w.insert("a", format!("package Item; use Moo; {patch}"));
        s.update(&w, "a");
        assert_eq!(s.reports(), &w.analyze());
        assert!(!s.rechecked().contains("other"));
        let r = &s.reports()["user"];
        let result = r
            .symbols()
            .iter()
            .find(|s| s.name == "$price" && s.declaration)
            .unwrap();
        assert_eq!(
            result.notation(),
            if known { "Int" } else { "Unchecked" },
            "{patch} {:?}",
            r.issues()
        );
        if !known {
            assert!(r.issues().iter().any(|i| i.code == "Unchecked"));
        }
    }
}

#[test]
fn role_applications_keep_their_own_transformations_across_sources() {
    let mut w = Workspace::default();
    w.insert("roles","package Left {use Mouse::Role; sub price($self): Int {2}} package Right {use Mouse::Role; sub qty($self): Int {3}}".into());
    w.insert("a", "package Item; use Mouse; def __PACKAGE__: Type; with 'Left' => {-alias=>{price=>'unit'},-excludes=>'price'};".into());
    w.insert(
        "z",
        "package Item; use Mouse; before 'unit' => sub {};".into(),
    );
    w.insert(
        "user",
        "sub total($item: Item) {my $p=$item->unit; my $q=$item->qty;}".into(),
    );
    w.insert("other", "sub qty { 'x' }".into());
    let mut s = w.snapshot();
    for (patch, known) in [
        ("with 'Right';", true),
        ("with 'Missing';", false),
        ("with 'Right';", true),
        ("", false),
        ("with 'Right';", true),
    ] {
        w.insert("b", format!("package Item; use Mouse; {patch}"));
        s.update(&w, "b");
        assert_eq!(s.reports(), &w.analyze());
        assert!(!s.rechecked().contains("other"));
        assert!(
            !s.reports()
                .values()
                .flat_map(|r| r.issues())
                .any(|i| i.code == "RoleConflict")
        );
        let user = &s.reports()["user"];
        assert_eq!(
            user.issues().is_empty(),
            known,
            "{patch} {:?}",
            user.issues()
        );
        if known {
            for var in ["$p", "$q"] {
                assert!(
                    user.symbols()
                        .iter()
                        .any(|s| s.name == var && s.declaration && s.notation() == "Int")
                );
            }
        }
    }
}

#[test]
fn caller_tracks_list_dependencies_even_when_fallback_types_are_identical() {
    let mut w = Workspace::default();
    w.insert(
        "consumer",
        "my (undef,$n)=columns(items=>[1]); my $check: Int=$n;".into(),
    );
    w.insert("unrelated", "sub other {1}".into());
    let mut s = w.snapshot();
    for (key, ok) in [("items", true), ("other", false), ("items", true)] {
        w.insert(
            "provider",
            format!("sub columns {{my (%p)=@_;my @v=@{{$p{{{key}}}||[]}};return (@v,7,'bad')}}"),
        );
        s.update(&w, "provider");
        compare(&w, &s, &["provider", "consumer"]);
        assert_eq!(s.reports()["consumer"].issues().is_empty(), ok, "{key}");
    }
}

#[test]
fn body_reads_propagate_only_through_the_export_that_used_them() {
    let mut w = Workspace::default();
    w.insert(
        "bridge",
        "package Bridge; sub first { A::read() } sub second { first() } sub other { 2 }".into(),
    );
    w.insert("used", "my $x: Int=Bridge::second();".into());
    w.insert("unrelated", "my $y=Bridge::other();".into());
    let mut s = w.snapshot();
    for value in ["1", "'oops'", "1", "", "1"] {
        if value.is_empty() {
            w.docs.remove("input");
        } else {
            w.insert("input", format!("package A; sub read {{ {value} }}"));
        }
        s.refresh(&w);
        assert_eq!(s.reports(), &w.analyze());
        assert!(!s.rechecked().contains("unrelated"), "{:?}", s.rechecked());
        assert!(s.rechecked().contains("used"));
    }
    w.insert(
        "bridge",
        "package Bridge; my $x=A::read(); sub first {$x} sub second {first()} sub other {$x}"
            .into(),
    );
    s.refresh(&w);
    w.insert("input", "package A; sub read { 'a' }".into());
    s.update(&w, "input");
    assert_eq!(s.reports(), &w.analyze());
    assert!(s.rechecked().contains("unrelated"));
}

#[test]
fn unresolved_cycle_survives_an_edit_to_an_independent_input_of_one_participant() {
    let mut w = Workspace::default();
    w.insert(
        "a",
        "package A; sub one { B::two() } sub value { C::input() }".into(),
    );
    w.insert("b", "package B; sub two { A::one() }".into());
    w.insert("z", "my $z=A::value();".into());
    let mut s = w.snapshot();
    assert!(
        s.reports()["a"]
            .issues()
            .iter()
            .any(|i| i.message.contains("recursive inference"))
    );
    for expr in ["1", "'abc'", "1"] {
        w.insert("c", format!("package C; sub input {{ {expr} }}"));
        s.update(&w, "c");
        assert_eq!(s.reports(), &w.analyze());
    }
}

#[test]
fn a_shadowing_constant_only_invalidates_readers_of_its_name() {
    let mut w = Workspace::default();
    w.insert(
        "base",
        "package Base; sub one($s: Any): Int {1} sub two($s: Any): Int {2}".into(),
    );
    w.insert("child", "package Child; use parent 'Base';".into());
    w.insert("x", "my $x=Child->one;".into());
    w.insert("y", "my $y=Child->two;".into());
    let mut s = w.snapshot();
    for extra in ["use constant one=>1;", "", "use constant one=>1;"] {
        w.insert(
            "child",
            format!("package Child; use parent 'Base'; {extra}"),
        );
        s.update(&w, "child");
        compare(&w, &s, &["child", "x"]);
    }
}

#[test]
fn opaque_reader_shape_is_independent_of_the_value_contract() {
    let mut w = Workspace::default();
    w.insert(
        "use",
        r#"
    package Item;
    sub pack_it {my ($x,@tail)=@_;return (@tail,42)}
    sub read_it {my $self=shift;my ($end)=pack_it($self->items);return $end}
    sub unrelated {1}
    "#
        .into(),
    );
    w.insert("other", "my $v=Item::unrelated()".into());
    let mut s = w.snapshot();
    for (decl, known) in [
        ("has items=>(is=>'ro');", true),
        ("has attr=>(is=>'bare',clearer=>'items');", false),
        ("has items=>(is=>'ro');around items=>sub {()};", false),
        ("has items=>(is=>'ro');", true),
    ] {
        w.insert("class", format!("package Item; use Moo; {decl}"));
        s.update(&w, "class");
        assert_eq!(s.reports(), &w.analyze());
        if decl.contains("clearer") {
            assert!(!s.rechecked().contains("other"), "{:?}", s.rechecked());
        }
        let r = &s.reports()["use"];
        let end = r
            .symbols()
            .iter()
            .find(|s| s.name == "$end" && s.declaration)
            .unwrap();
        assert_eq!(end.notation() == "Int", known, "{decl} {}", end.notation());
    }
}

#[test]
fn forwarded_list_segments_follow_source_changes_and_restore() {
    let mut w = Workspace::default();
    w.insert("wrapper", "sub relay { Producer::pack(@_) }".into());
    w.insert(
        "app",
        "my (undef,$second)=relay('tag'); my $check: Int=$second;".into(),
    );
    w.insert("unrelated", "sub other {1}".into());
    let mut s = w.snapshot();
    for (expr, ok) in [("@a,42,@a", true), ("@a,@a,42", false), ("@a,42,@a", true)] {
        w.insert(
            "lib",
            format!("package Producer; sub pack {{ my @a=@_;return ({expr}) }}"),
        );
        s.update(&w, "lib");
        compare(&w, &s, &["lib", "wrapper", "app"]);
        assert_eq!(s.reports()["app"].issues().is_empty(), ok);
    }
}

#[test]
fn repeated_buffer_notifications_skip_work_and_do_not_hide_other_changes() {
    let mut w = Workspace::default();
    let src = "package Topic; sub id(): Int;";
    w.insert("Topic.pt", src.into());
    w.insert("client.psgi", "use Topic; my $n: Int=Topic::id();".into());
    let mut s = w.snapshot();
    w.insert("Topic.pt", src.into());
    assert!(w.docs["Topic.pt"].same_revision(&s.workspace().docs["Topic.pt"]));
    s.update(&w, "Topic.pt");
    compare(&w, &s, &[]);
    let mut fresh = Workspace::default();
    fresh.insert("Topic.pt", src.into());
    w.docs
        .insert("Topic.pt".into(), fresh.docs.remove("Topic.pt").unwrap());
    s.refresh(&w);
    compare(&w, &s, &[]);
    assert!(w.docs["Topic.pt"].same_revision(&s.workspace().docs["Topic.pt"]));
    w.insert("Topic.pt", src.replace("Int", "Str"));
    s.update(&w, "client.psgi");
    assert_eq!(s.reports(), &w.analyze());
    assert!(
        s.reports()["client.psgi"]
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch")
    );
}

#[test]
fn captured_forwarder_tracks_an_added_changed_and_removed_contract() {
    let mut w = Workspace::default();
    w.insert(
        "client.pl",
        "use Sink; my $f = sub { Sink::put('event', @_) }; $f->(1);".into(),
    );
    w.insert("other.pl", "my $x=1;".into());
    let mut s = w.snapshot();
    for contract in [Some("Int"), Some("Str"), None, Some("Int")] {
        if let Some(t) = contract {
            w.insert(
                "Sink.pt",
                format!("package Sink; sub put($name: Str,$n: {t}): Int;"),
            );
        } else {
            w.docs.remove("Sink.pt");
        }
        s.refresh(&w);
        assert_eq!(s.reports(), &w.analyze());
        assert_eq!(
            s.reports()["client.pl"]
                .issues()
                .iter()
                .any(|d| d.code == "TypeMismatch"),
            contract == Some("Str")
        );
        assert!(!s.rechecked().contains("other.pl"));
    }
}

#[test]
fn selected_imports_distinguish_completion_from_body_reads() {
    let mut w = Workspace::default();
    let provider =
        "package K; our @EXPORT_OK=qw(Id Note); def Id: Type = Int; def Note: Type = Str;";
    w.insert("K.pt", provider.into());
    w.insert("id.pl", "use K qw(Id); my $n: Id = 1;".into());
    w.insert("note.pl", "use K qw(Note); my $s: Note = 's';".into());
    w.insert("qualified.pl", "use K (); my $s: K::Note = 's';".into());
    w.insert("spaced.pl", "use K (); my $s: K :: Note = 's';".into());
    let mut s = w.snapshot();
    for ty in ["Int", "Str"] {
        w.insert("K.pt", provider.replace("= Str", &format!("= {ty}")));
        s.update(&w, "K.pt");
        compare(&w, &s, &["K.pt", "note.pl", "qualified.pl", "spaced.pl"]);
        assert_eq!(
            s.reports()["qualified.pl"].issues().len(),
            usize::from(ty == "Int")
        );
    }
    for text in [provider.replace("Id Note", "Id"), provider.into()] {
        w.insert("K.pt", text);
        s.refresh(&w);
        assert_eq!(s.reports(), &w.analyze());
    }
}

#[test]
fn reexport_symbols_belong_to_the_publishing_package() {
    let mut w = Workspace::default();
    for (name, ty) in [("Origin", "Str"), ("Other", "Int")] {
        w.insert(
            &format!("{name}.pm"),
            format!("package {name}; our @EXPORT_OK=qw(Label); def Label: Type = {ty};"),
        );
    }
    w.insert("Facade.pm", "package Facade; use Origin qw(Label); our @EXPORT_OK=qw(Label); package Nested; use Other qw(Label);".into());
    w.insert(
        "reader.pl",
        "use Facade qw(Label); my $label: Label = 'name';".into(),
    );
    let mut state = w.snapshot();
    for ty in ["Str", "Int", "Str"] {
        w.insert(
            "Origin.pm",
            format!("package Origin; our @EXPORT_OK=qw(Label); def Label: Type = {ty};"),
        );
        state.refresh(&w);
        let report = &state.reports()["reader.pl"];
        assert_eq!(
            report.package_types("main").unwrap()["Label"].def.file,
            "Origin.pm"
        );
        assert_eq!(
            report.issues().len(),
            usize::from(ty == "Int"),
            "{:?}",
            report.issues()
        );
        assert_eq!(state.reports(), &w.analyze());
    }
}

#[test]
fn unchanged_interface_syntax_observes_rebound_imports_and_recovery() {
    let mut w = Workspace::default();
    let api = "package Api; use Model qw(Id); sub read_id($id: Id): Id;";
    let model = |ty: &str| format!("package Model; our @EXPORT_OK = qw(Id); def Id: Type = {ty};");
    w.insert("Model.pt", model("Int"));
    w.insert("Api.pt", api.into());
    w.insert(
        "caller.pl",
        "use Api (); my $id: Int = Api::read_id(7);".into(),
    );
    w.insert("Other.pt", "package Other; sub f(): Str;".into());
    let mut s = w.snapshot();
    assert!(
        s.reports().values().all(|r| r.issues().is_empty()),
        "{:?}",
        s.reports()
    );
    for (path, text, clean) in [
        ("Other.pt", "package Other; sub f(): Int;".into(), true),
        ("Model.pt", model("Str"), false),
        ("Model.pt", model("Int"), true),
        ("Api.pt", format!("{api} die;"), false),
        ("Other.pt", "package Other; sub g(): Int;".into(), false),
        ("Api.pt", api.into(), true),
    ] {
        w.insert(path, text);
        s.update(&w, path);
        assert_eq!(s.reports(), &w.analyze(), "{path}");
        assert_eq!(
            s.reports().values().all(|r| r.issues().is_empty()),
            clean,
            "{path}"
        );
        assert_eq!(s.rechecked().contains("caller.pl"), path != "Other.pt");
    }
}

#[test]
fn same_signature_record_edits_invalidate_callers() {
    let mut w = Workspace::default();
    let body = |key: &str| format!("package Cart; sub cost {{ my $o=shift; $o->{{{key}}} * 2 }}");
    w.insert("Cart.pm", body("price"));
    w.insert("app.pl", "my $n = Cart::cost({price=>42});".into());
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
    w.insert("app.pl", "my $n = Price::cost({n=>undef});".into());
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
