use kataron::{Workspace, workspace::Snapshot};

fn compare(w: &Workspace, s: &Snapshot, expected: &[&str]) {
    assert_eq!(
        s.rechecked,
        expected.iter().map(|p| p.to_string()).collect()
    );
    let all = w.analyze();
    assert!(s.reports.keys().eq(all.keys()));
    for (path, r) in all {
        let incremental = &s.reports[&path];
        assert_eq!(incremental.issues, r.issues, "{path}");
        assert_eq!(incremental.symbols, r.symbols, "{path}");
        assert_eq!(incremental.expressions, r.expressions, "{path}");
        assert_eq!(incremental.imported_types, r.imported_types, "{path}");
        assert_eq!(incremental.evidence, r.evidence, "{path}");
        assert_eq!(incremental.dispatch, r.dispatch, "{path}");
        assert_eq!(incremental.result_paths, r.result_paths, "{path}");
        assert_eq!(incremental.requirements, r.requirements, "{path}");
        assert_eq!(incremental.guarded_uses, r.guarded_uses, "{path}");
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
        s.reports["middle"]
            .issues
            .iter()
            .any(|i| i.code == "Unchecked")
    );
    for body in ["'bad'", "1"] {
        w.insert("leaf", format!("package A; sub price {{ {body} }}"));
        s.update(&w, "leaf");
        compare(&w, &s, &["leaf", "middle", "client"]);
        assert_eq!(s.reports["client"].issues.len(), usize::from(body != "1"));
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
        s.reports.values().all(|r| r.issues.is_empty()),
        "{:?}",
        s.reports
    );
    w.insert(
        "a",
        "package A; our @EXPORT_OK=qw(Id); def Id: Type = Str;".into(),
    );
    s.update(&w, "a");
    compare(&w, &s, &["a", "b", "c"]);
    assert_eq!(s.reports["c"].issues[0].code, "TypeMismatch");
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
    assert!(s.reports["client"].issues.is_empty());
    for (method, errors) in [("sub label($self: Any): Str { 's' }", 1), ("", 0)] {
        w.insert("sub", format!("package Child; use parent 'Base'; {method}"));
        s.update(&w, "sub");
        compare(&w, &s, &["sub", "client"]);
        assert_eq!(s.reports["client"].issues.len(), errors);
    }
    w.insert("sub", "package Child; use parent qw(Base Other);".into());
    s.update(&w, "sub");
    compare(&w, &s, &["sub", "client", "other", "base"]);
    assert!(s.reports["client"].issues.is_empty());
    w.insert("sub", "package Child; our @ISA=parents();".into());
    s.update(&w, "sub");
    compare(&w, &s, &["sub", "client", "other", "base"]);
    assert_eq!(s.reports["client"].issues[0].code, "Unchecked");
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
    assert!(s.reports["client"].issues.is_empty());
    assert!(!s.reports["client"].dispatch.is_empty());
    assert!(!s.reports["client"].requirements.is_empty());
    for (member, expected) in [("sub method($self: Any): Int {1}", 1), ("", 0)] {
        w.insert("source", format!("package HTTP::Request; {member}"));
        s.update(&w, "source");
        compare(&w, &s, &["source", "client"]);
        let issues = &s.reports["client"].issues;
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
        s.reports["client"].issues.is_empty(),
        "{:?}",
        s.reports["client"].issues
    );
    for body in ["'quote'", "1"] {
        w.insert(
            "model",
            format!("package Product; sub new {{bless {{}},shift}} sub price {{{body}}}"),
        );
        s.update(&w, "model");
        compare(&w, &s, &["model", "client"]);
        assert_eq!(s.reports["client"].issues.len(), usize::from(body != "1"));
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
    assert_eq!(s.reports["client"].issues.len(), 1);
    w.insert(
        "policy",
        "package D; use parent qw(B C); use mro 'c3';".into(),
    );
    s.update(&w, "policy");
    compare(&w, &s, &["parents", "policy", "client"]);
    assert!(s.reports["client"].issues.is_empty());
}
