use kataron::{Report, Workspace};
use std::{path::Path, process::Command};

fn inferred(report: &Report, name: &str, expected: &str) {
    let s = report
        .symbols()
        .iter()
        .find(|s| s.declaration && s.name == name)
        .unwrap_or_else(|| panic!("missing {name}: {:?}", report.issues()));
    assert_eq!(s.notation(), expected, "{name}: {:?}", report.issues());
}

const API: &str = r#"
package Shop::Catalog;
our @EXPORT = qw(product);
our @EXPORT_OK = qw(Item lookup stock);
def Item: Type = +{ name: Str, price: Int };
sub product($id: Int): Item;
sub lookup<a: Type>($key: a): a;
sub stock($class: Any, $id: Int): Int;
"#;

#[test]
fn declarations_work_without_source_and_preserve_call_site_types() {
    let mut w = Workspace::default();
    w.insert("types/Shop/Catalog.pt", API.into());
    w.insert(
        "app.pl",
        r#"
use Shop::Catalog qw(product lookup Item);
my $item: Item=product(1);
my $cost=$item->{price};
my $label=lookup('tea');
my $qty=Shop::Catalog->stock(1);
my $bad=product('tea');
"#
        .into(),
    );
    let r = w.analyze();
    assert!(r["types/Shop/Catalog.pt"].issues().is_empty());
    let app = &r["app.pl"];
    inferred(app, "$cost", "Int");
    inferred(app, "$label", "Str");
    inferred(app, "$qty", "Int");
    assert_eq!(app.issues().len(), 1, "{:?}", app.issues());
    assert_eq!(app.issues()[0].code, "TypeMismatch");
    assert_eq!(
        app.origin(&app.issues()[0]).unwrap().def.file,
        "types/Shop/Catalog.pt"
    );
}

#[test]
fn public_contract_checks_plain_body_in_either_file_order() {
    for (stub, source) in [("a.pt", "z.pm"), ("z.pt", "a.pm")] {
        let mut w = Workspace::default();
        w.insert(stub, API.into());
        w.insert(
            source,
            r#"package Shop::Catalog; use Exporter 'import';
our @EXPORT=qw(stock);
sub product { my $id=shift; return { name=>'tea',price=>$id }; }
sub stock { my ($klass,$sku)=@_; return 'bad'; }
1;"#
            .into(),
        );
        w.insert(
            "app.pl",
            "use Shop::Catalog; my $amount=product(3)->{price};".into(),
        );
        let r = w.analyze();
        assert!(r[stub].issues().is_empty());
        assert!(
            r["app.pl"].issues().is_empty(),
            "{:?}",
            r["app.pl"].issues()
        );
        inferred(&r["app.pl"], "$amount", "Int");
        let lib = &r[source];
        inferred(lib, "$id", "Int");
        inferred(lib, "$sku", "Int");
        assert_eq!(lib.issues().len(), 1, "{:?}", lib.issues());
        assert_eq!(lib.issues()[0].code, "TypeMismatch");
    }
}

#[test]
fn invalid_interfaces_publish_no_partial_bindings() {
    for extra in [
        "sub bad($x: Int): Int { $x }",
        "sub untyped;",
        "sub missing($x): Int;",
        "sub defaulted($x: Int = 1): Int;",
        "sub computed($x: Int = produce()): Int;",
        "sub reordered($x: Int = undef, $y: Int): Int;",
        "use Other (init());",
        "BEGIN { die 'side effect' }",
        "package Second;",
        "my $x=1;",
        "print 1;",
        "1;",
    ] {
        let mut w = Workspace::default();
        w.insert("A.pt", format!("package A; sub value(): Int; {extra}"));
        w.insert("app.pl", "my $x=A::value();".into());
        let reports = w.analyze();
        assert!(
            reports["A.pt"]
                .issues()
                .iter()
                .any(|d| d.code == "InvalidInterface"),
            "{extra} {:?}",
            reports["A.pt"].issues()
        );
        inferred(&reports["app.pl"], "$x", "Unchecked");
    }
}

#[test]
fn explicit_source_and_duplicate_contracts_are_not_silently_replaced() {
    let mut w = Workspace::default();
    w.insert("A.pt", "package A; sub value(): Int;".into());
    w.insert("A.pm", "package A; sub value(): Str { 'x' }".into());
    w.insert("app.pl", "my $x=A::value();".into());
    let r = w.analyze();
    assert!(
        r["A.pt"]
            .issues()
            .iter()
            .any(|d| d.code == "InterfaceConflict")
    );
    inferred(&r["app.pl"], "$x", "Str");
    w.insert("A.pm", "package A; sub value($x) { $x }".into());
    assert!(
        w.analyze()["A.pt"]
            .issues()
            .iter()
            .any(|d| d.code == "InterfaceConflict")
    );
    w.insert("A.pm", "package A; sub value(): Int { 1 }".into());
    assert!(w.analyze().values().all(|r| r.issues().is_empty()));
    w.insert("B.pt", "package A; sub value(): Str;".into());
    assert!(
        w.analyze()
            .values()
            .flat_map(|r| r.issues())
            .any(|d| d.code == "DuplicateDefinition")
    );
}

#[test]
fn removing_or_repairing_a_contract_does_not_leave_a_stale_binding() {
    let mut w = Workspace::default();
    w.insert("app.pl", "my $n=A::value();".into());
    let mut snapshot = w.snapshot();
    for (path, text, want) in [
        ("A.pt", Some("package A; sub value(): Int;"), "Int"),
        ("A.pm", Some("package A; sub value { 1 }"), "Int"),
        ("A.pt", Some("package A; sub value(): Str;"), "Str"),
        ("A.pm", None, "Str"),
        ("A.pt", Some("package A; sub value(): Str {1}"), "Unchecked"),
        ("A.pt", Some("package A; sub value(): Num;"), "Num"),
        ("A.pt", None, "Unchecked"),
    ] {
        if let Some(text) = text {
            w.insert(path, text.into())
        } else {
            w.docs.remove(path);
        }
        snapshot.update(&w, path);
        inferred(&snapshot.reports()["app.pl"], "$n", want);
        for (p, r) in w.analyze() {
            assert_eq!(r.issues(), snapshot.reports()[&p].issues());
            assert_eq!(r.symbols(), snapshot.reports()[&p].symbols());
        }
    }
}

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
fn effect_bounds_and_defaults_survive_indirect_workspace_changes() {
    let mut w = Workspace::default();
    w.insert(
        "Catalog.pt",
        "package Catalog; our @EXPORT=qw(price); sub price[Pure](): Int;".into(),
    );
    w.insert(
        "Catalog.pm",
        "package Catalog; sub price { Data::get() }".into(),
    );
    w.insert("Data.pm", "package Data; sub get { 1 }".into());
    w.insert("app.pl", "use Catalog; my $n=price();".into());
    let mut snapshot = w.snapshot();
    for body in ["'wrong'", "say 2; 1", "2"] {
        w.insert("Data.pm", format!("package Data; sub get {{ {body} }}"));
        snapshot.update(&w, "Data.pm");
        let fresh = w.analyze();
        for (p, r) in fresh {
            assert_eq!(r.issues(), snapshot.reports()[&p].issues());
            assert_eq!(r.symbols(), snapshot.reports()[&p].symbols());
        }
        assert_eq!(
            snapshot.reports()["Catalog.pm"].issues().is_empty(),
            body == "2",
            "{body}"
        );
        inferred(&snapshot.reports()["app.pl"], "$n", "Int");
    }
}

#[test]
fn opt_in_exports_do_not_leak_implementation_defaults() {
    let mut w = Workspace::default();
    w.insert(
        "A.pm",
        "package A; use Exporter 'import'; our @EXPORT = qw(price); sub price { 1 }".into(),
    );
    w.insert(
        "A.pt",
        "package A; our @EXPORT_OK = qw(price); sub price(): Int;".into(),
    );
    w.insert("default.pl", "use A; my $cost = price();".into());
    w.insert("named.pl", "use A qw(price); my $cost = price();".into());
    let r = w.analyze();
    inferred(&r["default.pl"], "$cost", "Unchecked");
    inferred(&r["named.pl"], "$cost", "Int");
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
fn interface_self_requires_class_evidence_in_the_implementation() {
    for (body, valid) in [
        (
            "my ($class) = @_; my $h={}; bless $h, $class; return $h",
            true,
        ),
        ("return bless {}, 'Client'", true),
        ("return bless {}, 'Other'", false),
        ("return {}", false),
        ("return $_[0]", false),
    ] {
        let mut w = Workspace::default();
        w.insert(
            "Client.pt",
            "package Client; sub new($class: Str): Self;".into(),
        );
        w.insert(
            "Client.pm",
            format!("package Client; sub new {{ {body} }} 1;"),
        );
        let r = w.analyze();
        let issues = &r["Client.pm"].issues();
        assert_eq!(issues.is_empty(), valid, "{body}: {issues:?}");
        if !valid {
            assert_eq!(issues[0].code, "TypeMismatch", "{body}: {issues:?}");
        }
    }
}

#[test]
fn shipped_interfaces_check_optional_arguments_methods_and_fields() {
    let mut w = Workspace::default();
    kataron_project::load(&mut w, Path::new("ext/lib")).unwrap();
    w.insert(
        "app.pl",
        r#"
use HTTP::Tiny;
use Mojo::URL;
use HTTP::Status;
use Mojo::Util qw(trim unindent);
my $c=HTTP::Tiny->new;
my $good=$c->get('https://shop.invalid');
my $code=RC_OK();
my $text=unindent('  tea');
my $form=$c->www_form_urlencode([sku=>'red']);
my $missing=$c->get;
my $wrong=$c->get(45);
my $opts=$c->get('url',undef);
my $price=$good->{price};
my $badform=$c->www_form_urlencode(3);
my $cross=Mojo::URL->new->to_abs($c);
my $oops=trim([]);
"#
        .into(),
    );
    let r = w.analyze();
    let app = &r["app.pl"];
    inferred(app, "$code", "Int");
    inferred(app, "$text", "Str");
    inferred(app, "$form", "Str");
    let codes = app.issues().iter().map(|i| i.code).collect::<Vec<&str>>();
    assert_eq!(
        codes,
        [
            "ArityMismatch",
            "TypeMismatch",
            "TypeMismatch",
            "UnknownField",
            "TypeMismatch",
            "TypeMismatch",
            "TypeMismatch"
        ],
        "{:?}",
        app.issues()
    );
}

#[test]
fn catalog_client_preserves_types_through_the_perl_include_path() {
    let output = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("check")
        .args([
            "--strict",
            "--no-project-rules",
            "--json",
            "--types",
            "-Iext/lib",
            "tests/fixtures/ext/catalog.pl",
        ])
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(output.status.success(), "{}", report["diagnostics"]);
    assert_eq!(report["files"], 6);
    let vars = report["types"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["file"].as_str().unwrap().ends_with("catalog.pl"))
        .map(|s| (s["name"].as_str().unwrap(), s["type"].as_str().unwrap()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let expected: std::collections::BTreeMap<&str, &str> =
        serde_json::from_str(include_str!("fixtures/ext/catalog.types.json")).unwrap();
    assert_eq!(vars, expected);
}

#[test]
fn incomplete_providers_leave_unsupported_calls_open() {
    let mut w = Workspace::default();
    kataron_project::load(&mut w, Path::new("ext/lib")).unwrap();
    w.insert(
        "app.pl",
        r#"
use HTTP::Tiny;
use HTTP::Status qw(status_message);
use Mojo::URL;
use Mojo::Util qw(trim);
use Module::Runtime qw(module_notional_filename);
my $status=status_message([]);
my $filename=module_notional_filename([]);
my $a=HTTP::Tiny->new->future_api();
my $b=HTTP::Status::future_api();
my $c=Mojo::URL->new->future_api();
my $d=Mojo::Util::future_api();
my $e=Module::Runtime::future_api();
"#
        .into(),
    );
    let reports = w.analyze();
    let app = &reports["app.pl"];
    for name in ["$a", "$b", "$c", "$d", "$e"] {
        inferred(app, name, "Unchecked");
    }
    assert_eq!(
        app.issues().iter().map(|i| i.code).collect::<Vec<_>>(),
        [
            "TypeMismatch",
            "TypeMismatch",
            "Unchecked",
            "Unchecked",
            "Unchecked",
            "Unchecked",
            "Unchecked"
        ],
        "{:?}",
        app.issues()
    );
}

#[test]
fn removing_each_catalog_provider_invalidates_only_supported_evidence() {
    let mut w = Workspace::default();
    let root = Path::new("ext/lib");
    kataron_project::load(&mut w, root).unwrap();
    w.insert("app.pl", include_str!("fixtures/ext/catalog.pl").into());
    let mut s = w.snapshot();
    let original = w.analyze();
    for (file, name) in [
        ("HTTP/Tiny.pt", "$body"),
        ("HTTP/Status.pt", "$missing"),
        ("Mojo/URL.pt", "$base"),
        ("Mojo/Util.pt", "$sku"),
        ("Module/Runtime.pt", "$adapter"),
    ] {
        let path = w
            .docs
            .keys()
            .find(|key| key.ends_with(file))
            .unwrap()
            .clone();
        let doc = w.docs.remove(&path).unwrap();
        s.update(&w, &path);
        inferred(&s.reports()["app.pl"], name, "Unchecked");
        assert_eq!(s.reports(), &w.analyze(), "removed {file}");
        w.docs.insert(path.clone(), doc);
        s.update(&w, &path);
        assert_eq!(s.reports(), &original, "restored {file}");
    }
}
