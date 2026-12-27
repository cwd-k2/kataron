use super::inferred;
use kataron::Workspace;

#[test]
fn interpolation_is_an_operation_and_never_a_string_subtype() {
    let mut w = Workspace::default();
    w.insert(
        "Show.pt",
        "package Show; sub render[Pure](@parts: Interpolated): Str; sub take[Pure]($s: Str): Str;"
            .into(),
    );
    w.insert(
        "Key.pt",
        r#"package Key; def __PACKAGE__: Type; use overload '""' => 'display';
        sub display[IO]($self: __PACKAGE__, $other: Undef, $swap: Str): Str;
        sub key[Pure](): __PACKAGE__;"#
            .into(),
    );
    w.insert(
        "ok",
        "my $k=Key::key(); my $s=Show::render($k, 'x', 1, undef); my $again=Show::render($k);"
            .into(),
    );
    w.insert(
        "storage",
        "my $k=Key::key(); Show::render($k); my $str: Str=$k; Show::take($k);".into(),
    );
    w.insert(
        "effects",
        "sub label[Pure](): Str { Show::render(Key::key()) }".into(),
    );
    w.insert("array", "Show::render([]);".into());
    w.insert("wrapper", "sub wrap {my ($a)=@_; Show::render($a)}".into());
    w.insert("rejected", "wrap([]);".into());
    w.insert("unknown", "wrap(missing());".into());
    w.insert(
        "implicit",
        r#"sub describe[Pure](): Str { my $k=Key::key(); "value $k" }"#.into(),
    );
    w.insert("invalid", "sub accept($x: Interpolated): Str {'x'}".into());
    let r = w.analyze();
    for path in ["Show.pt", "Key.pt", "ok"] {
        assert!(r[path].issues().is_empty(), "{path} {:?}", r[path].issues());
    }
    inferred(&r["ok"], "$again", "Str");
    let wrapper = &r["wrapper"];
    assert!(
        wrapper
            .requirements_at(4)
            .unwrap()
            .contains("arg 1: Interpolated")
    );
    assert!(
        r["unknown"]
            .issues()
            .iter()
            .any(|d| d.message.contains("interpolation input"))
    );
    assert_eq!(
        r["storage"]
            .issues()
            .iter()
            .filter(|i| i.code == "TypeMismatch")
            .count(),
        2,
        "{:?}",
        r["storage"].issues()
    );
    for (path, code) in [
        ("effects", "EffectMismatch"),
        ("array", "TypeMismatch"),
        ("rejected", "TypeMismatch"),
        ("invalid", "InvalidSignature"),
        ("implicit", "EffectMismatch"),
        ("unknown", "Unchecked"),
    ] {
        assert!(
            r[path].issues().iter().any(|i| i.code == code),
            "{path} {:?}",
            r[path].issues()
        );
    }
}

#[test]
fn interpolation_requires_a_named_usable_hook_on_every_arm() {
    let mut ws = Workspace::default();
    ws.insert(
        "Render.pt",
        "package Render; sub line[State]($v: Interpolated): Str;".into(),
    );
    ws.insert(
        "consumer",
        "my $v=@ARGV ? Text::make() : 's'; Render::line($v);".into(),
    );
    let mapping = r#"use overload q{""} => 'show';"#;
    for (decl, sig, valid) in [
        (
            mapping,
            "[State]($s: __PACKAGE__, $o: Undef, $flip: Str): Str",
            true,
        ),
        (
            "",
            "[State]($s: __PACKAGE__, $o: Undef, $flip: Str): Str",
            false,
        ),
        (mapping, "[State]($s: __PACKAGE__): Str", false),
        (
            mapping,
            "[State]($s: __PACKAGE__, $o: Int, $flip: Str): Str",
            false,
        ),
        (
            mapping,
            "[State]($s: __PACKAGE__, $o: Undef, $flip: Str): Int",
            false,
        ),
        (
            mapping,
            "($s: __PACKAGE__, $o: Undef, $flip: Str): Str",
            false,
        ),
    ] {
        ws.insert("Text.pt",format!("package Text; def __PACKAGE__: Type; {decl} sub make[Pure](): __PACKAGE__; sub show{sig};"));
        let r = ws.analyze();
        assert!(
            r["Text.pt"].issues().is_empty(),
            "{:?}",
            r["Text.pt"].issues()
        );
        assert_eq!(
            r["consumer"].issues().is_empty(),
            valid,
            "{sig} {:?}",
            r["consumer"].issues()
        );
    }
}
