use super::inferred;
use kataron::Workspace;

#[test]
fn readonly_hash_reads_keep_the_receiver_nominal_and_the_slot_optional() {
    let mut w = Workspace::default();
    w.insert(
        "Bag.pt",
        r#"package Bag;
        def __PACKAGE__<T: Type>: Type { readonly [Str]: T }
        sub make(): Bag<Int>;
        sub name($self: __PACKAGE__): Str;"#
            .into(),
    );
    w.insert(
        "ok",
        r#"my $bag=Bag::make();
        my $v=$bag->{foo}; my $key='k'; my $other=$bag->{$key};
        my @keys=keys %$bag; my @present=values %$bag;
        my $name=$bag->name; my $direct=Bag::make()->{item};
        my $probe=exists $bag->{absent};"#
            .into(),
    );
    w.insert(
        "bad",
        r#"my $b=Bag::make(); my $alias=$b;
        my $bad: Int=$b->{foo};
        $b->{foo}=1;
        delete $alias->{foo};
        $b->{foo}++;
        $b->{foo} //= 2;
        my $slot=\$b->{foo};
        my $seq=$b->[0];
        my $copy: HashRef<Int>=$b;"#
            .into(),
    );
    let r = w.analyze();
    for path in ["Bag.pt", "ok"] {
        assert!(r[path].issues().is_empty(), "{:?}", r[path].issues());
    }
    for name in ["$v", "$other", "$direct"] {
        inferred(&r["ok"], name, "Int | Undef");
    }
    inferred(&r["ok"], "@keys", "Array<Str>");
    inferred(&r["ok"], "@present", "Array<Int>");
    inferred(&r["ok"], "$name", "Str");
    let issues = r["bad"].issues();
    assert_eq!(
        issues
            .iter()
            .filter(|d| d.message.contains("readonly"))
            .count(),
        5,
        "{issues:?}"
    );
    assert_eq!(
        issues.iter().filter(|d| d.code == "TypeMismatch").count(),
        8,
        "{issues:?}"
    );
}

#[test]
fn changing_only_a_hash_view_rechecks_direct_and_indirect_readers() {
    let mut w = Workspace::default();
    let view = "package Bag; def __PACKAGE__<T: Type>: Type { readonly [Str]: T }";
    w.insert("Bag.pt", view.into());
    w.insert("Source.pt", "package Source; sub get(): Bag<Int>;".into());
    w.insert("direct", "my $item=Source::get()->{a};".into());
    w.insert("each", "my @items=values %{Source::get()};".into());
    w.insert("unrelated", "sub fee { 7 }".into());
    let mut state = w.snapshot();
    for next in [
        view.replace("]: T", "]: Str"),
        view.replace(" { readonly [Str]: T }", ";"),
        view.into(),
    ] {
        w.insert("Bag.pt", next.clone());
        state.update(&w, "Bag.pt");
        let fresh = w.analyze();
        for path in ["direct", "each"] {
            assert_eq!(&state.reports()[path], &fresh[path], "{next} {path}");
            assert!(state.rechecked().contains(path));
        }
        assert!(
            !state.rechecked().contains("unrelated"),
            "{:?}",
            state.rechecked()
        );
        assert_eq!(state.reports(), &fresh);
        if next.ends_with(';') {
            assert!(
                fresh["direct"]
                    .issues()
                    .iter()
                    .any(|d| d.code == "TypeMismatch")
            );
        } else {
            let ty = if next == view { "Int" } else { "Str" };
            inferred(&fresh["direct"], "$item", &format!("{ty} | Undef"));
            inferred(&fresh["each"], "@items", &format!("Array<{ty}>"));
        }
    }
}

#[test]
fn hash_reader_is_interface_only_and_never_exposes_private_fields() {
    let view = "package Bag; def __PACKAGE__: Type { readonly [Str]: Int }";
    for (path, text) in [
        ("Bag.pm", view.to_string()),
        ("Bag.pt", view.replace("[Str]", "[Num]")),
        ("Bag.pt", view.replace("Int", "Void")),
    ] {
        let mut w = Workspace::default();
        w.insert(path, text);
        let r = w.analyze();
        assert!(
            r[path].issues().iter().any(|d| d.code == "InvalidType"),
            "{:?}",
            r[path].issues()
        );
    }
    for (api, src) in [("a.pt", "z.pm"), ("z.pt", "a.pm")] {
        let mut w = Workspace::default();
        w.insert(api, format!("{view} sub get(): __PACKAGE__;"));
        w.insert(src, "package Bag; def __PACKAGE__: Type;".into());
        w.insert("app", "my $value=Bag::get()->{x};".into());
        let r = w.analyze();
        inferred(&r["app"], "$value", "Int | Undef");
        w.insert(
            src,
            "package Bag; def __PACKAGE__: Type { secret: Str }".into(),
        );
        let r = w.analyze();
        assert!(
            r.values()
                .flat_map(|r| r.issues())
                .any(|d| d.code == "InterfaceConflict")
        );
        inferred(&r["app"], "$value", "Unchecked");
    }
}
