use super::compare;
use kataron::Workspace;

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
        "my $ctx=+{}; Forward::send($ctx,'key'); Forward::send($ctx,[]); Forward::send($ctx,42);"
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
