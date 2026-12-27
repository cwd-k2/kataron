use super::{API, inferred};
use kataron::Workspace;
use std::{path::Path, process::Command};

#[test]
fn cli_discovers_contracts_but_never_emits_or_executes_them() {
    let mut w = Workspace::default();
    kataron_project::load(&mut w, Path::new("example/ext")).unwrap();
    assert_eq!(w.docs.len(), 2);
    let (reports, proofs) = kataron_emit::analyze_runtime(&w);
    assert!(proofs.is_empty());
    let app = w.docs.keys().find(|p| p.ends_with(".pl")).unwrap();
    inferred(&reports[app], "$degrees", "Num");
    let emitted = kataron_emit::emit_checked_perl(&w, app, true).unwrap();
    assert!(!emitted.contains("sub deg2rad") && emitted.contains("use Math::Trig"));
    let stub = w.docs.keys().find(|p| p.ends_with(".pt")).unwrap();
    assert!(kataron_emit::emit_native_perl(&w, stub, false, true).is_err());
    for mode in ["emit", "run", "materialize"] {
        let o = Command::new(env!("CARGO_BIN_EXE_kataron"))
            .args([mode, stub])
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(2));
        assert!(o.stdout.is_empty());
        assert!(String::from_utf8_lossy(&o.stderr).contains(".pt"));
    }
}

#[test]
fn single_file_loading_pairs_siblings_and_follows_only_named_interfaces() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("kataron-sidecar-{}", std::process::id()));
    let lib = root.join("lib/Shop");
    fs::create_dir_all(&lib).unwrap();
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::write(
        lib.join("Types.pt"),
        "package Shop::Types; our @EXPORT_OK = qw(Id); def Id: Type = Int;",
    )
    .unwrap();
    fs::write(
        lib.join("Catalog.pt"),
        "package Shop::Catalog; use Shop::Types qw(Id); sub price($id: Id): Int;",
    )
    .unwrap();
    let module = lib.join("Catalog.pm");
    fs::write(
        &module,
        "package Shop::Catalog; sub price { my $id=shift; return 'bad'; }",
    )
    .unwrap();
    let app = root.join("bin/app.pl");
    fs::write(
        &app,
        "use Shop::Catalog (); my $price=Shop::Catalog::price(3); my $name=Local::name();",
    )
    .unwrap();
    fs::write(app.with_extension("pt"), "package Local; sub name(): Str;").unwrap();
    fs::write(root.join("bin/other.pt"), "die 'unrelated';").unwrap();
    let mut ws = Workspace::default();
    kataron_project::load(&mut ws, &app).unwrap();
    assert_eq!(ws.docs.len(), 4);
    let r = ws.analyze();
    assert!(
        r.values().all(|r| r.issues().is_empty()),
        "{:?}",
        r.values().flat_map(|r| r.issues()).collect::<Vec<_>>()
    );
    let client = &r[app.canonicalize().unwrap().to_str().unwrap()];
    inferred(client, "$price", "Int");
    inferred(client, "$name", "Str");
    let mut ws = Workspace::default();
    kataron_project::load(&mut ws, &module).unwrap();
    assert_eq!(ws.docs.len(), 3);
    let r = ws.analyze();
    let body = &r[module.canonicalize().unwrap().to_str().unwrap()];
    inferred(body, "$id", "Int");
    assert_eq!(body.issues().len(), 1);
    assert_eq!(body.issues()[0].code, "TypeMismatch");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn single_cli_input_finds_lib_without_a_project_or_installed_perl() {
    let o = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("check")
        .args([
            "--strict",
            "--no-project-rules",
            "--types",
            "example/ext/angles.pl",
        ])
        .output()
        .unwrap();
    assert!(o.status.success());
    let types = String::from_utf8(o.stdout).unwrap();
    assert!(types.contains("$degrees: Num") && types.contains("Trig.pt"));
}

#[test]
fn perl_search_path_is_ordered_transitive_and_declaration_only() {
    use std::{env, fs};
    let dir = env::temp_dir().join(format!("kataron-perl-inc-{}", std::process::id()));
    let app = dir.join("project");
    let first = dir.join("site perl");
    let second = dir.join("vendor");
    for root in [&first, &second, &app] {
        fs::create_dir_all(root.join("Store")).unwrap();
    }
    fs::write(
        first.join("Store/Types.pt"),
        "package Store::Types; our @EXPORT_OK=qw(Item); def Item: Type = +{ price: Int };",
    )
    .unwrap();
    fs::write(
        first.join("Store/API.pt"),
        "package Store::API; use Store::Types qw(Item); sub find($id: Int): Item;",
    )
    .unwrap();
    fs::write(
        first.join("Store/API.pm"),
        "package Store::API; BEGIN { die 'never execute' } sub find { 'bad' } 1;",
    )
    .unwrap();
    fs::write(first.join("Store/Unused.pt"), "die 'unrelated';").unwrap();
    fs::write(first.join("Hook.pm"), "open my $out, '>', 'executed'; 1;").unwrap();
    fs::write(
        second.join("Store/API.pt"),
        "package Store::API; sub find($id: Int): +{ price: Str };",
    )
    .unwrap();
    let caller = app.join("app.pl");
    let src = "use Store::API (); my $cost=Store::API::find(2)->{price};";
    fs::write(&caller, src).unwrap();
    let check = |path: &Path, opts: &[&str], offline: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kataron"));
        cmd.arg("check");
        cmd.current_dir(&app)
            .env("PERL5LIB", env::join_paths([&first, &second]).unwrap())
            .env("PERL5OPT", "-MHook");
        if offline {
            cmd.env("PATH", "");
        }
        let output = cmd
            .args(["--no-project-rules", "--strict", "--types"])
            .args(opts)
            .arg(path)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output);
        String::from_utf8(output.stdout).unwrap()
    };
    for path in [&app, &caller] {
        let types = check(path, &[], false);
        assert!(
            types.contains("$cost: Int") && types.contains("Types.pt"),
            "{types}"
        );
        assert!(!types.contains("API.pm"));
    }
    assert!(!app.join("executed").exists());
    assert!(check(&caller, &[], true).contains("$cost: Int"));
    assert!(check(&caller, &["-I", second.to_str().unwrap()], false).contains("$cost: Str"));
    assert!(check(&caller, &[&format!("-I{}", second.display())], true).contains("$cost: Str"));
    fs::write(&caller, format!("use lib qw(../vendor); {src}")).unwrap();
    assert!(check(&caller, &[], false).contains("$cost: Str"));
    fs::write(
        app.join("app.pt"),
        "package Store::API; sub find($id: Int): +{ price: Num };",
    )
    .unwrap();
    for path in [&app, &caller] {
        assert!(check(path, &[], false).contains("$cost: Num"));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn version_and_configuration_are_not_export_requests() {
    let mut w = Workspace::default();
    w.insert("Shop/Catalog.pt", API.into());
    w.insert(
        "Locale/TextDomain.pt",
        include_str!("../../../ext/lib/Locale/TextDomain.pt").into(),
    );
    for (path, src) in [
        (
            "version.pl",
            "use Shop::Catalog 1.20; my $a=product(3)->{price};",
        ),
        (
            "named.pl",
            "use Shop::Catalog v1.2.3 qw(lookup); my $a=lookup(1);",
        ),
        (
            "domain.pl",
            "use Locale::TextDomain 1.20 qw(Orders-UI); my $a=__x('Hi {user}', user=>'Lin');",
        ),
        (
            "dirs.pl",
            "use Locale::TextDomain 'Shop', './catalog'; my $a=__n('one','many',2);",
        ),
        (
            "off.pl",
            "use Locale::TextDomain 1.20 (); my $a=__('test');",
        ),
        ("disabled.pl", "no Locale::TextDomain; my $a=__('test');"),
        ("empty.pl", "use Locale::TextDomain qw(); my $a=__('test');"),
        (
            "dynamic.pl",
            "use Locale::TextDomain get_domain(); my $a=__('test');",
        ),
        (
            "error.pl",
            "use Locale::TextDomain 'Shop'; my $a=__n('one','many',[]);",
        ),
        (
            "effects.pl",
            "use Locale::TextDomain 'Shop'; sub label[Pure](): Str { __('test') }",
        ),
    ] {
        w.insert(path, src.into());
    }
    let reports = w.analyze();
    for path in [
        "Locale/TextDomain.pt",
        "version.pl",
        "named.pl",
        "domain.pl",
        "dirs.pl",
    ] {
        assert!(
            reports[path].issues().is_empty(),
            "{path}: {:?}",
            reports[path].issues()
        );
    }
    inferred(&reports["version.pl"], "$a", "Int");
    inferred(&reports["domain.pl"], "$a", "Str");
    for (path, code) in [
        ("off.pl", "Unchecked"),
        ("empty.pl", "Unchecked"),
        ("disabled.pl", "Unchecked"),
        ("dynamic.pl", "Unchecked"),
        ("error.pl", "TypeMismatch"),
        ("effects.pl", "EffectMismatch"),
    ] {
        assert!(
            reports[path].issues().iter().any(|d| d.code == code),
            "{path}: {:?}",
            reports[path].issues()
        );
    }
}

#[test]
fn unary_imports_leave_later_list_items_with_the_caller() {
    let mut w = Workspace::default();
    w.insert(
        "Locale/TextDomain.pt",
        include_str!("../../../ext/lib/Locale/TextDomain.pt").into(),
    );
    w.insert(
        "ui.pl",
        r#"
use Locale::TextDomain qw(Orders);
my %labels=(add=>__ 'Add', edit=>' '. __ 'Edit', remove=>__ 'Remove', count=>3);
my $name=$labels{edit};
my $count=$labels{count};
sub pair($text: Str, $id: Int): Int { $id }
my $ok=pair(__ 'Close', 2);
my ($label,$number)=(__ 'Open', 8);
"#
        .into(),
    );
    w.insert(
        "bad.pl",
        r#"
package Bad;
use Locale::TextDomain 'Orders';
sub pair($text: Str, $id: Int): Int { $id }
my $wrong=pair(__ 'Close', []);
my $bad=__('Open', 8);
"#
        .into(),
    );
    let reports = w.analyze();
    let r = &reports["ui.pl"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    for (name, expected) in [
        ("$name", "Str"),
        ("$count", "Int"),
        ("$ok", "Int"),
        ("$label", "Str"),
        ("$number", "Int"),
    ] {
        inferred(r, name, expected);
    }
    assert_eq!(
        reports["bad.pl"]
            .issues()
            .iter()
            .map(|d| d.code)
            .collect::<Vec<_>>(),
        ["TypeMismatch", "ArityMismatch"]
    );
}

#[test]
fn version_is_outside_the_rewrite_span_and_providers_are_reversible() {
    let doc = kataron::Document::new("use Shop::Catalog 1.20 qw(Item product);".into());
    let args = kataron::source::import_arguments(doc.root().first().unwrap()).unwrap();
    assert_eq!(&doc.text[args.replaceable.unwrap()], "qw(Item product)");
    let mut w = Workspace::default();
    w.insert(
        "client.pl",
        "use Locale::TextDomain 'Shop'; my $text=__('message');".into(),
    );
    let mut snap = w.snapshot();
    let original = snap.reports().clone();
    for enable in [true, false, true] {
        let file = "Locale/TextDomain.pt";
        if enable {
            w.insert(
                file,
                include_str!("../../../ext/lib/Locale/TextDomain.pt").into(),
            );
        } else {
            w.docs.remove(file);
        }
        snap.update(&w, file);
        assert_eq!(snap.reports(), &w.analyze());
        if enable {
            inferred(&snap.reports()["client.pl"], "$text", "Str");
        } else {
            assert_eq!(snap.reports(), &original);
        }
    }
}
