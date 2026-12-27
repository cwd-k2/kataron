use super::{codes, inferred, report};
use kataron::Workspace;

#[test]
fn omitted_effects_propagate_through_bodies_callbacks_and_recursion() {
    let src = r#"sub even($x: Int): Bool { $x ? odd($x-1) : true }
    sub odd($x: Int): Bool { $x ? even($x-1) : false }
    sub emit($x: Int): Int { say $x; $x }
    sub log_rec($n: Int): Int { $n ? log_rec($n-1) : emit(0) }
    sub relay<E: Effect>($f: [E]() -> Int): Int { $f->() }
    my $plain = sub ($n: Int): Int { $n * 2 };
    my $logged = sub (): Int { relay(sub { log_rec(2) }) };
    "#;
    let r = report(src);
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for name in ["even", "odd", "$plain"] {
        assert!(inferred(&r, name).contains("[Pure]"), "{name}");
    }
    for name in ["emit", "log_rec", "$logged"] {
        assert!(inferred(&r, name).contains("[IO]"), "{name}");
    }
    assert!(inferred(&r, "relay").contains("[E]"));
    assert!(
        codes(&format!("{src} sub deny[Pure](): Int {{ log_rec(2) }}")).contains(&"EffectMismatch")
    );
}

#[test]
fn pure_requires_a_body_or_an_explicit_promise() {
    for declaration in [
        "sub target(): Int;",
        "sub target[AnyEffect](): Int { 1 }",
        "sub target(): Int { external() }",
    ] {
        let r = report(&format!(
            "{declaration} sub wrapper(): Int {{ target() }} sub strict[Pure](): Int {{ wrapper() }}"
        ));
        assert!(!inferred(&r, "wrapper").contains("[Pure]"));
        assert!(
            r.issues().iter().any(|d| d.code == "Unproven"),
            "{declaration}"
        );
    }
    assert!(codes("sub target[Pure](): Int; sub checked[Pure](): Int { target() }").is_empty());
}

#[test]
fn recursive_effects_can_shrink_after_an_editor_change() {
    let mut w = Workspace::default();
    let source = "sub count($n: Int): Int { return count($n-1) if $n; say 1; 0 }";
    w.insert("lib.pl", source.into());
    w.insert("app.pl", "sub run[Pure](): Int { count(4) }".into());
    let mut snapshot = w.snapshot();
    assert_eq!(
        snapshot.reports()["app.pl"].issues()[0].code,
        "EffectMismatch"
    );
    w.insert("lib.pl", source.replace("say 1;", ""));
    snapshot.update(&w, "lib.pl");
    assert_eq!(
        inferred(&snapshot.reports()["lib.pl"], "count"),
        "[Pure](Int) -> Int"
    );
    assert!(snapshot.reports()["app.pl"].issues().is_empty());
}

#[test]
fn implicit_callbacks_own_their_arguments() {
    let r = report(
        r#"
        my $cb = sub { my ($x) = @_; 42 }; my $answer = $cb->(1,2);
        my $apply: (Int) -> Int = sub { my $n = shift; $n };
        my $bad: (Str) -> Int = sub { my $s = shift; $s };
        my $fixed = sub ($v: Int): Int { $v }; $fixed->(1,2);
    "#,
    );
    assert_eq!(inferred(&r, "$answer"), "Int");
    assert_eq!(inferred(&r, "$n"), "Int");
    assert_eq!(inferred(&r, "$s"), "Str");
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch", "ArityMismatch"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn try_callback_returns_do_not_constrain_the_enclosing_function() {
    let r = report(
        r#"use Try::Tiny;
        sub run(): Int { try { return 'text' } or warn 'no'; return 2; }
    "#,
    );
    assert!(
        r.issues().iter().all(|d| d.code == "Unchecked"),
        "{:?}",
        r.issues()
    );
    assert!(inferred(&r, "run").ends_with(" -> Int"));
}

#[test]
fn imported_handler_modifiers_preserve_both_callback_scopes() {
    for condition in ["if", "unless"] {
        let source = format!(
            r#"use Try::Tiny;
            sub run($flag: Int): Int {{
                try {{ my $t: Int='bad1'; return 'text' }}
                catch {{ my $u: Int='bad2'; return 'caught' }} {condition} $flag;
                return 2;
            }}
            sub following {{ 1 }}
        "#
        );
        let r = report(&source);
        assert!(
            !r.issues().iter().any(|i| i.code == "Syntax"),
            "{:?}",
            r.issues()
        );
        assert_eq!(
            r.issues()
                .iter()
                .filter(|i| i.code == "TypeMismatch")
                .count(),
            2,
            "{:?}",
            r.issues()
        );
        assert!(inferred(&r, "run").ends_with(" -> Int"));
        assert!(inferred(&r, "following").ends_with(" -> Int"));
    }
    for prelude in [
        "use v5.16; use Try::Tiny;",
        "use Try::Tiny qw(try catch);",
        "use v5.40; no feature 'try'; use Try::Tiny;",
    ] {
        assert!(
            !codes(&format!(
                "{prelude} try {{ 1 }} catch {{ 2 }} unless $flag;"
            ))
            .contains(&"Syntax"),
            "{prelude}"
        );
    }
    for bad in [
        "try { 1 } catch { 2 } unless $flag;",
        "use Try::Tiny (); try { 1 } catch { 2 } unless $flag;",
        "use Try::Tiny qw(try); try { 1 } catch { 2 } unless $flag;",
        "use v5.40; use Try::Tiny; try { 1 } catch { 2 } unless $flag;",
        "use Try::Tiny; use feature 'try'; try { 1 } catch { 2 } unless $flag;",
        "use Try::Tiny; try { 1 } catch { 2 } unless ;",
        "use Try::Tiny; try { 1 } catch { my $a=; } unless $flag;",
    ] {
        assert!(codes(bad).contains(&"Syntax"), "{bad}");
    }
}
