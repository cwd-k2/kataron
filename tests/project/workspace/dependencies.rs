use super::compare;
use kataron::Workspace;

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
