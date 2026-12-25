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
    compare(&w, &s, &["sub", "client", "other", "base"]);
    assert!(s.reports()["client"].issues().is_empty());
    w.insert("sub", "package Child; our @ISA=parents();".into());
    s.update(&w, "sub");
    compare(&w, &s, &["sub", "client", "other", "base"]);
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
    compare(&w, &s, &["parents", "policy", "client"]);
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
    compare(&w, &s, &["b", "c", "d"]);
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
