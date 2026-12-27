use kataron::{Report, Workspace};
use std::{path::Path, process::Command};

#[path = "interfaces/arity.rs"]
mod arity;
#[path = "interfaces/hash_reads.rs"]
mod hash_reads;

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
        assert_eq!(&w.analyze(), snapshot.reports(), "{path} {text:?}");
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
            "package Client; sub new($class: Str): __PACKAGE__;".into(),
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

#[test]
fn contextual_results_specialize_per_use_and_check_both_implementation_arms() {
    let mut w = Workspace::default();
    w.insert(
        "Inventory.pt",
        r#"
package Inventory;
our @EXPORT_OK=qw(find tokens);
sub find[IO](): Context<Int, Tuple<Str, Int>>;
sub tokens<a: Type>[Pure]($v:a): Context<a, Array<a>>;
"#
        .into(),
    );
    w.insert(
        "app.pl",
        r#"
use Inventory qw(find tokens);
my $n=find();
my ($sku,$count)=find();
my $word=tokens("red");
my @ids=tokens(1);
sub take($a:Str,$b:Int): Int { return $b }
my $ok=take(find());
sub discarded {find(); 1}
sub wrap { return find() }
my @w=wrap();
"#
        .into(),
    );
    let good = r#"package Inventory;
sub find { wantarray ? ("sku",42) : 1 }
sub tokens { my ($v)=@_; return $v unless wantarray; return ($v,$v); }
"#;
    let mut s = w.snapshot();
    for (text, error) in [
        (good.to_string(), None),
        (good.replace(": 1", ": 'oops'"), Some("scalar return")),
        (good.replace("42", "'oops'"), Some("list return")),
        (good.replace("($v,$v)", "($v,'oops')"), Some("list element")),
        (good.to_string(), None),
    ] {
        w.insert("Inventory.pm", text);
        s.update(&w, "Inventory.pm");
        assert_eq!(s.reports(), &w.analyze());
        let reports = s.reports();
        let issues = reports["Inventory.pm"].issues();
        if let Some(context) = error {
            assert!(
                issues
                    .iter()
                    .any(|i| i.code == "TypeMismatch" && i.message.contains(context)),
                "{issues:?}"
            );
        } else {
            assert!(issues.is_empty(), "{issues:?}");
        }
        let app = &reports["app.pl"];
        assert!(app.issues().is_empty(), "{:?}", app.issues());
        for (name, ty) in [
            ("$n", "Int"),
            ("$sku", "Str"),
            ("$count", "Int"),
            ("$word", "Str"),
            ("@ids", "Array<Int>"),
            ("$ok", "Int"),
            ("discarded", "[IO]() -> Int"),
            ("@w", "Tuple<Str, Int>"),
        ] {
            inferred(app, name, ty);
        }
    }
}

#[test]
fn contextual_conventions_do_not_become_storage_or_runtime_contracts() {
    for result in [
        "Context<Tuple<Int,Str>, Array<Str>>",
        "Context<Int, ArrayRef<Int>>",
        "Context<Void, Tuple<Str>>",
        "Context<Int>",
        "Context<Int, Array<Str>> | Undef",
    ] {
        let mut w = Workspace::default();
        w.insert("Local.pt", format!("package Local; sub f(): {result};"));
        assert!(
            w.analyze()["Local.pt"]
                .issues()
                .iter()
                .any(|d| d.code == "InvalidSignature"),
            "{result}"
        );
    }
    for (path, code) in [
        (
            "Local.pt",
            "package Local; sub f($x:Context<Str, Tuple<Int>>): Int;",
        ),
        ("app.pl", "sub f(): Context<Str, Tuple<Int>> {1}"),
    ] {
        let mut w = Workspace::default();
        w.insert(path, code.into());
        assert!(
            w.analyze()[path]
                .issues()
                .iter()
                .any(|d| d.code == "InvalidSignature")
        );
    }
}

#[test]
fn flattened_arguments_retain_element_contracts_and_possible_arity() {
    let mut w = Workspace::default();
    w.insert(
        "Source.pt",
        "package Source; sub values<a: Type>($v:a): Context<a, Array<a>>;".into(),
    );
    w.insert(
        "app.pl",
        r#"
sub strings(@items: Str) { my $first=$items[0]; 1 }
sub pair($x:Str,$y:Str): Int { 1 }
strings(Source::values('ok'));
strings(Source::values(42));
strings('ok', 'fine', 3);
pair(Source::values('ok'));
"#
        .into(),
    );
    let reports = w.analyze();
    let app = &reports["app.pl"];
    inferred(app, "$first", "Str | Undef");
    assert_eq!(
        app.issues().iter().map(|i| i.code).collect::<Vec<_>>(),
        ["TypeMismatch", "TypeMismatch", "Unchecked"],
        "{:?}",
        app.issues()
    );
    assert!(app.issues()[1].message.contains("argument 3"));
    assert!(app.issues()[2].message.contains("list expansion"));
}

#[test]
fn database_rows_keep_missing_values_and_effects() {
    let mut w = Workspace::default();
    kataron_project::load(&mut w, Path::new("ext/lib")).unwrap();
    w.insert("app.pl", include_str!("fixtures/ext/database.pl").into());
    let reports = w.analyze();
    let expected: std::collections::BTreeMap<String, String> =
        serde_json::from_str(include_str!("fixtures/ext/database.types.json")).unwrap();
    assert!(reports.values().all(|r| r.issues().is_empty()));
    for (name, ty) in expected {
        inferred(&reports["app.pl"], &name, &ty);
    }
    w.insert(
        "app.pl",
        r#"
use DBI; use DBI::db qw(Database);
my $dbh=DBI->connect("dbi:Sponge:");
die unless defined $dbh;
my $st=$dbh->prepare("select id,price");
die unless defined $st;
my @items=$st->fetchrow_array;
my $value=$dbh->selectrow_array($st);
my $price:Int=$items[1];
my $wrong=$dbh->selectrow_array(42);
my $refs=$dbh->selectrow_arrayref($st);
sub discard($db: Database) { $db->selectrow_array("select 1"); 1 }
"#
        .into(),
    );
    let reports = w.analyze();
    let app = &reports["app.pl"];
    inferred(app, "@items", "Array<Num | Str | Undef>");
    inferred(app, "$value", "Num | Str | Undef");
    inferred(app, "$refs", "ArrayRef<Num | Str | Undef> | Undef");
    inferred(app, "discard", "[Exn | IO | State](Object<DBI::db>) -> Int");
    assert_eq!(
        app.issues().iter().map(|i| i.code).collect::<Vec<_>>(),
        ["TypeMismatch", "TypeMismatch"],
        "{:?}",
        app.issues()
    );
}

#[test]
fn list_results_distinguish_an_array_reference_from_its_contents() {
    for (expr, accepts_ref) in [
        ("wantarray ? [42] : 0", true),
        ("return 0 unless wantarray; [42]", true),
        ("if (wantarray) { return [42] } else { return 0 }", true),
        ("my @items=(42); wantarray ? @items : 0", false),
        (
            "my @items=(42); return 0 unless wantarray; return @items",
            false,
        ),
    ] {
        for (list, expected) in [
            ("Tuple<ArrayRef<Int>>", accepts_ref),
            ("Array<Int>", !accepts_ref),
        ] {
            let mut w = Workspace::default();
            w.insert(
                "Local.pt",
                format!("package Local; sub fetch(): Context<Int, {list}>;"),
            );
            w.insert("Local.pm", format!("package Local; sub fetch {{ {expr} }}"));
            let reports = w.analyze();
            let issues = reports["Local.pm"].issues();
            if expected {
                assert!(issues.is_empty(), "{expr} {list} {issues:?}");
            } else {
                assert!(
                    issues.iter().any(|d| d.code == "TypeMismatch"),
                    "{expr} {list} {issues:?}"
                );
            }
        }
    }
}

#[test]
fn an_unknown_spread_keeps_obligations_on_the_fixed_prefix() {
    let mut w = Workspace::default();
    w.insert(
        "app.pl",
        r#"
sub pair($x:Str, $y:Int): Int { 1 }
sub notify { my ($sink, $msg) = @_; $sink->send($msg) }
pair(42, split /,/, $ENV{DATA});
pair(split(/,/, $ENV{DATA}), 42);
notify("not an object", split /,/, $ENV{DATA});
notify(split /,/, $ENV{DATA});
"#
        .into(),
    );
    let reports = w.analyze();
    let issues = reports["app.pl"].issues();
    // The last 42 can be in either slot. Only the first 42 is certainly wrong.
    assert_eq!(
        issues.iter().filter(|i| i.code == "TypeMismatch").count(),
        1,
        "{issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i.message.contains("argument 1 of pair")),
        "{issues:?}"
    );
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.message.contains("supports send/1"))
            .count(),
        1,
        "{issues:?}"
    );
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.message.contains("list expansion"))
            .count(),
        4,
        "{issues:?}"
    );
}

#[test]
fn pinned_interfaces_select_one_release_offline() {
    use kataron_project::{LOCK, PerlPath, load_installed};
    let root = std::env::temp_dir().join(format!("kataron-pins-{}", std::process::id()));
    for (version, ty) in [("1.0", "Int"), ("2.0", "Str")] {
        let dir = root.join(".kataron/interfaces/Shop").join(version);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Pricing.pt"),
            format!("package Pricing; sub price(): {ty};"),
        )
        .unwrap();
    }
    let load = |pins: &str| {
        let mut w = Workspace::default();
        w.insert("main.pl", "use Pricing; my $n=Pricing::price();".into());
        std::fs::write(root.join(LOCK), pins).unwrap();
        load_installed(&mut w, &PerlPath::default(), &root).map(|_| w)
    };
    for (version, ty) in [("1.0", "Int"), ("2.0", "Str")] {
        let w = load(&format!("Pricing Shop {version}\nUnused Shop {version}")).unwrap();
        assert_eq!(w.docs.len(), 2);
        inferred(&w.analyze()["main.pl"], "$n", ty);
    }
    for pins in [
        "Pricing Shop 3.0",
        "Pricing Shop 1.0\nOther Shop 2.0",
        "Pricing ../other 1.0",
        "Pricing Shop 1.0\nPricing Shop 1.0",
    ] {
        assert!(load(pins).is_err(), "{pins}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn select_interfaces_from_literal_versions_without_running_code() {
    use kataron_project::{Installed, LOCK, PerlPath};
    let root = std::env::temp_dir().join(format!("kt-versions-{}", std::process::id()));
    let module = root.join("Pricing.pm");
    let flag = root.join("executed");
    for (v, ty) in [("3", "Int"), ("4", "Str")] {
        let dir = root.join(".kataron/interfaces/Shop").join(v);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Pricing.pt"),
            format!("package Pricing; sub price(): {ty};"),
        )
        .unwrap();
    }
    let lock = root.join(LOCK);
    let ranges = "Pricing Shop 3 v1.2.0 v1.3.0\nPricing Shop 4 v1.3.0 2";
    std::fs::write(&lock, ranges).unwrap();
    let inc = PerlPath::from_dirs([root.to_str().unwrap()]);
    let mut w = Workspace::default();
    w.insert("main.pl", "use Pricing; my $n=Pricing::price();".into());
    let mut current = Installed::default();
    let refresh = |c: &mut Installed, w: &mut Workspace| c.refresh(w, &inc, &root, |_| false);
    assert!(refresh(&mut current, &mut w).is_err());
    assert!(current.affected(&module));
    let mut snapshot = w.snapshot();
    for (decl, ty, release) in [
        ("package Pricing; our $VERSION='1.002_003';", "Int", "3"),
        ("package Pricing v1.3.0;", "Str", "4"),
        (
            "package Pricing; use version; our $VERSION=qv('1.2');",
            "Int",
            "3",
        ),
        (
            "package Pricing; use version 0.77 qw(declare); our $VERSION=declare('1.3');",
            "Str",
            "4",
        ),
        (
            "package Pricing; use version 'qv'; our $VERSION=qv(q{1.2});",
            "Int",
            "3",
        ),
        (
            "package Pricing; use version; our $VERSION=version::qv('1.2');",
            "Int",
            "3",
        ),
        (
            "package Pricing; use version; our $VERSION=version::declare('1.2');",
            "Int",
            "3",
        ),
        (
            "package Pricing; use version; our $VERSION=version->qv(q{1.2});",
            "Int",
            "3",
        ),
        (
            "package Pricing; use version; our $VERSION=version->declare('1.2');",
            "Int",
            "3",
        ),
        (
            "package Pricing; use version; our $VERSION=version->parse('1.2');",
            "Str",
            "4",
        ),
        (
            "package Pricing; use version; our $VERSION=version->new(q{1.002_003});",
            "Int",
            "3",
        ),
        (
            "package Pricing; BEGIN { our $VERSION=q(1.003); }",
            "Str",
            "4",
        ),
        ("package Pricing; $Pricing::VERSION=1.002;", "Int", "3"),
        (
            "package Pricing; { $Pricing::VERSION='1.002'; }",
            "Int",
            "3",
        ),
    ] {
        std::fs::write(
            &module,
            format!(
                "{decl} BEGIN {{ open my $f, '>', '{}' }} 1;",
                flag.display()
            ),
        )
        .unwrap();
        refresh(&mut current, &mut w).unwrap();
        assert!(!flag.exists());
        assert_eq!(current.selection("Pricing").unwrap().release, release);
        assert_eq!(w.docs.len(), 2);
        snapshot.refresh(&w);
        assert_eq!(snapshot.reports(), &w.analyze(), "{decl}");
        inferred(&snapshot.reports()["main.pl"], "$n", ty);
    }
    for decl in [
        "{ last if rand(); $Pricing::VERSION='1.002'; }",
        "{ $Pricing::VERSION='1.002' if rand() }",
        "our $VERSION=compute();",
        "our $VERSION=2;",
        "our $VERSION=1.002; $VERSION=1.003;",
        "# our $VERSION=1.002;",
        "our $VERSION=1.002; $VERSION=dynamic();",
        "our $VERSION=1.002; $VERSION=1.003 if rand();",
        "our $VERSION=1.002; BEGIN { $VERSION=1.003 }",
        "our $VERSION=1.002; $VERSION++;",
        "our $VERSION=1.002; ($other,$VERSION)=(1,1.003);",
        "my $VERSION; $VERSION=1.002;",
        "our $VERSION=1.002; undef $VERSION;",
        "our $VERSION=version->parse(other());",
        "our $VERSION=version->declare(1.20);",
        "our $VERSION=version->declare('1.2', '2.0');",
        "our $VERSION=Fake->declare('1.2');",
        "our $VERSION=version::parse('1.002');",
        "our $VERSION=version::new('1.002');",
        "our $VERSION=version::qv(compute());",
        "our $VERSION=qv('1.2');",
        "use version (); our $VERSION=qv('1.2');",
        "use version; our $VERSION=declare('1.2');",
        "use version qw(declare); our $VERSION=qv('1.2');",
        "use version; our $VERSION=qv('1.2'); sub qv { '1.003' }",
        "use version; use Other qw(qv); our $VERSION=qv('1.2');",
        "use version; our $VERSION=qv(compute());",
        "package Other; use version; package Pricing; our $VERSION=qv('1.2');",
        "our $VERSION=qv('1.2'); use version;",
        "our $VERSION=q{1.2} . '0';",
    ] {
        std::fs::write(&module, format!("package Pricing; {decl}")).unwrap();
        assert!(refresh(&mut current, &mut w).is_err(), "{decl}");
        assert_eq!(w.docs.len(), 1);
        assert!(current.selection("Pricing").is_none());
        snapshot.refresh(&w);
        assert_eq!(snapshot.reports(), &w.analyze(), "{decl}");
    }
    std::fs::write(
        &module,
        "package Pricing; our $VERSION=version->declare('.01');",
    )
    .unwrap();
    std::fs::write(&lock, "Pricing Shop 3 v0.1.0 v0.2.0").unwrap();
    refresh(&mut current, &mut w).unwrap();
    assert_eq!(current.selection("Pricing").unwrap().release, "3");
    std::fs::write(&module, "package Pricing v1.2.3;").unwrap();
    std::fs::write(&lock, ranges.replace("v1.3.0 2", "1.002 2")).unwrap();
    assert!(
        refresh(&mut current, &mut w)
            .unwrap_err()
            .to_string()
            .contains("overlapping")
    );
    std::fs::write(&lock, ranges).unwrap();
    refresh(&mut current, &mut w).unwrap();
    snapshot.refresh(&w);
    assert_eq!(snapshot.reports(), &w.analyze());
    inferred(&snapshot.reports()["main.pl"], "$n", "Int");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn immutable_catalog_installs_and_updates_offline() {
    use kataron_project::LOCK;
    use std::fs;
    let tmp = std::env::temp_dir().join(format!("kataron-vendor-{}", std::process::id()));
    let root = tmp.join("app");
    let catalog = tmp.join("catalog");
    let first = "package Pricing; sub price(): Int;";
    let next = "package Pricing; sub price(): Str;";
    let a = "67998e97f7003c1ff1f9d8b555214018ea382a9305c0971d2ed99ea97c39e777";
    let b = "af502e705d61b8b60f0e386e65caa7be331b5b723059161bf07592689562692d";
    fs::create_dir_all(&root).unwrap();
    for (r, data) in [
        ("1", first),
        ("2", next),
        ("3", "package Pricing; BEGIN { die };"),
    ] {
        let dir = catalog.join("Shop").join(r);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Pricing.pt"), data).unwrap();
    }
    let client = root.join("app.pl");
    fs::write(&client, "use Pricing; my $price: Int=Pricing::price();").unwrap();
    let lock = root.join(LOCK);
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_kataron"))
            .args(args)
            .current_dir(&root)
            .output()
            .unwrap()
    };
    let install = || run(&["vendor-interfaces", catalog.to_str().unwrap()]);
    let check = || run(&["check", "--strict", "--json", "app.pl"]);
    let old = root.join(".kataron/interfaces/Shop/1/Pricing.pt");
    for invalid in [
        "Pricing Shop 1",
        "Pricing Shop 1 sha256=123",
        "Pricing Shop 3 sha256=d6452d22a88698ec9a6ec0b6328e310443b8edeb48ed9115268a6b239bcc8143",
    ] {
        fs::write(&lock, invalid).unwrap();
        assert!(!install().status.success());
        assert!(!old.exists());
    }
    fs::write(&lock, format!("Pricing Shop 1 sha256={a}")).unwrap();
    assert!(install().status.success());
    assert!(install().status.success());
    assert!(check().status.success());
    fs::write(&old, next).unwrap();
    assert!(!install().status.success());
    assert_eq!(fs::read_to_string(&old).unwrap(), next);
    let bad = check();
    assert!(!bad.status.success());
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("SHA-256"),
        "{bad:?}"
    );
    fs::remove_file(&old).unwrap();
    assert!(install().status.success());
    fs::write(&lock, format!("Pricing Shop 2 sha256={b}")).unwrap();
    assert!(install().status.success());
    fs::remove_dir_all(catalog).unwrap();
    let updated = check();
    assert!(
        String::from_utf8_lossy(&updated.stdout).contains("TypeMismatch"),
        "{updated:?}"
    );
    fs::write(&lock, format!("Pricing Shop 1 sha256={a}")).unwrap();
    assert!(check().status.success());
    fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn version_and_configuration_are_not_export_requests() {
    let mut w = Workspace::default();
    w.insert("Shop/Catalog.pt", API.into());
    w.insert(
        "Locale/TextDomain.pt",
        include_str!("../ext/lib/Locale/TextDomain.pt").into(),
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
        include_str!("../ext/lib/Locale/TextDomain.pt").into(),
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
            w.insert(file, include_str!("../ext/lib/Locale/TextDomain.pt").into());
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

#[test]
fn path_class_preserves_receiver_changes_and_rejects_null_components() {
    let mut w = Workspace::default();
    for (file, src) in [
        ("Path/Class.pt", include_str!("../ext/lib/Path/Class.pt")),
        (
            "Path/Class/Dir.pt",
            include_str!("../ext/lib/Path/Class/Dir.pt"),
        ),
        (
            "Path/Class/File.pt",
            include_str!("../ext/lib/Path/Class/File.pt"),
        ),
        (
            "client",
            "use Path::Class; my $d=dir('a')->subdir('b'); my $f=$d->file('x'); my $name=$f->parent->basename; my $path=file($d,'x')->stringify; my $root=dir();",
        ),
        ("null", "use Path::Class qw(dir); my $d=dir(undef);"),
        (
            "wrong",
            "use Path::Class; my $f=file('x'); my $d=$f->subdir('b');",
        ),
        (
            "pure",
            "use Path::Class; sub path[Pure](): Str { dir('a')->stringify }",
        ),
    ] {
        w.insert(file, src.into());
    }
    let r = w.analyze();
    for (path, report) in &r {
        if !matches!(path.as_str(), "null" | "wrong" | "pure") {
            assert!(report.issues().is_empty(), "{path} {:?}", report.issues());
        }
    }
    for (name, ty) in [
        ("$d", "Object<Path::Class::Dir>"),
        ("$f", "Object<Path::Class::File>"),
        ("$name", "Str"),
        ("$path", "Str"),
        ("$root", "Object<Path::Class::Dir>"),
    ] {
        inferred(&r["client"], name, ty);
    }
    for (path, code) in [
        ("null", "TypeMismatch"),
        ("wrong", "Unchecked"),
        ("pure", "EffectMismatch"),
    ] {
        assert!(
            r[path].issues().iter().any(|d| d.code == code),
            "{path} {:?}",
            r[path].issues()
        );
    }
}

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

#[test]
fn variadic_interface_bodies_see_an_optional_tail_after_the_required_prefix() {
    let mut w = Workspace::default();
    w.insert(
        "T.pt",
        r#"package T;
        sub first(@n: Int): Int;
        sub tail($class: Str, @n: Int): Int;
        sub unpacked($class: Str, @n: Int): Int;
        sub positional($class: Str, @n: Int): Int;
        sub relay($class: Str, @n: Int): Int;
        sub only($n: Int): Int;
    "#
        .into(),
    );
    w.insert(
        "T.pm",
        r#"package T;
        sub first { shift }
        sub tail { my $self=shift; shift }
        sub unpacked { my ($class,@lines)=@_; return $lines[0] }
        sub positional { return $_[1] }
        sub relay { my $self=shift; only(@_) }
        sub only { 1 }
    "#
        .into(),
    );
    let mut state = w.snapshot();
    let report = &state.reports()["T.pm"];
    inferred(report, "@lines", "Array<Int>");
    inferred(report, "$class", "Str");
    assert_eq!(
        report
            .issues()
            .iter()
            .filter(|d| d.code == "TypeMismatch")
            .count(),
        4,
        "{:?}",
        report.issues()
    );
    assert!(
        report
            .issues()
            .iter()
            .any(|d| d.code == "Unchecked" && d.message.contains("argument count"))
    );
    w.insert(
        "T.pm",
        r#"package T;
        sub first { shift // 0 }
        sub tail { my $self=shift; shift // 0 }
        sub unpacked { my ($class,@lines)=@_; return $lines[0] // 0 }
        sub positional { return $_[1] // 0 }
        sub relay { tail(@_) }
        sub only { 1 }
    "#
        .into(),
    );
    state.update(&w, "T.pm");
    assert_eq!(state.reports(), &w.analyze());
    let r = &state.reports()["T.pm"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
}

#[test]
fn a_dynamic_line_must_pass_a_nominal_guard_before_entering_a_typed_list() {
    let mut w = Workspace::default();
    w.insert(
        "Item.pt",
        "package Item; def __PACKAGE__: Type; sub store(@entries: __PACKAGE__): Int;".into(),
    );
    for (expr, valid) in [
        ("$_ isa Item ? $_ : die 'bad'", true),
        ("$_ isa Item ? $_ : ()", true),
        ("$_ isa Item ? $_ : 'wrong'", false),
        ("$_ isa $dynamic ? $_ : die 'bad'", false),
        ("$_ isa Item ? 'wrong' : $_", false),
        ("$_", false),
    ] {
        w.insert(
            "client.pl",
            format!(
                "sub save {{ my ($entries,$dynamic)=@_; Item::store(map {{ {expr} }} @$entries) }}"
            ),
        );
        let all = w.analyze();
        let r = &all["client.pl"];
        assert_eq!(r.issues().is_empty(), valid, "{expr}: {:?}", r.issues());
    }
}

#[test]
fn optional_arguments_may_be_absent_but_slurping_does_not_insert_undef() {
    let mut w = Workspace::default();
    w.insert(
        "Q.pt",
        r#"package Q;
        sub maybe($x: Str = undef): Str;
        sub mixed($x: Str = undef, @ns: Int): Str;
        sub unpack($x: Str = undef, @ns: Int): Str;
        sub last_value($x: Str, $n: Int = undef, @nums: Int): Int;
        sub at($x: Str = undef, @ns: Int): Str;
    "#
        .into(),
    );
    w.insert(
        "Q.pm",
        r#"package Q;
        sub maybe { shift }
        sub mixed { shift }
        sub unpack { my ($x,@values)=@_; return $x }
        sub last_value { pop }
        sub at { return $_[0] }
        maybe(); mixed(); unpack(); last_value('x'); at();
    "#
        .into(),
    );
    let reports = w.analyze();
    let r = &reports["Q.pm"];
    inferred(r, "$x", "Str | Undef");
    inferred(r, "@values", "Array<Int>");
    assert_eq!(r.issues().len(), 5, "{:?}", r.issues());
    assert!(
        r.issues()
            .iter()
            .all(|d| d.code == "TypeMismatch" && d.message.contains("return"))
    );
}

#[test]
fn projected_getters_read_private_layouts_only_inside_the_owner() {
    let mut w = Workspace::default();
    w.insert(
        "Item.pt",
        r#"package Item;
        def __PACKAGE__: Type { meta: +{ code: Int } }
        sub code($self: __PACKAGE__): Int;
    "#
        .into(),
    );
    let source = "package Item; sub meta { $_[0]->{meta} } sub code { $_[0]->meta->{code} }";
    w.insert("Item.pm", source.into());
    w.insert(
        "Other.pt",
        "package Other; sub fetch($item: Item): Int;".into(),
    );
    w.insert(
        "Other.pm",
        "package Other; sub fetch { $_[0]->meta->{code} }".into(),
    );
    let mut state = w.snapshot();
    assert!(state.reports()["Item.pm"].issues().is_empty());
    assert!(
        state.reports()["Other.pm"]
            .issues()
            .iter()
            .any(|d| d.code == "Unchecked")
    );
    w.insert("Item.pm", source.replace("->{code}", "->{typo}"));
    state.update(&w, "Item.pm");
    assert_eq!(state.reports(), &w.analyze());
    assert!(
        state.reports()["Item.pm"]
            .issues()
            .iter()
            .any(|d| d.code == "UnknownField")
    );
}

#[test]
fn returned_callbacks_and_tuples_check_literal_values_in_context() {
    let mut w = Workspace::default();
    w.insert("F.pt","package F; sub row[Pure]($n: Int): TupleRef<Int, Str>; sub build(): [Pure](Int) -> TupleRef<Int, Str>;".into());
    let good = "package F; sub row { [shift, 'ok'] } sub build { return sub { row(shift) } }";
    w.insert("F.pm", good.into());
    let r = w.analyze();
    assert!(r["F.pm"].issues().is_empty(), "{:?}", r["F.pm"].issues());
    let inline = good.replace("row(shift)", "[shift, 'ok']");
    w.insert("F.pm", inline.clone());
    assert!(w.analyze()["F.pm"].issues().is_empty());
    for broken in [
        inline.replace("sub { [shift, 'ok']", "sub { return ['bad', shift]"),
        good.replace("[shift, 'ok']", "['wrong', shift]"),
        good.replace("row(shift)", "row('bad')"),
        good.replace("row(shift)", "say 'log'; row(shift)"),
    ] {
        w.insert("F.pm", broken);
        assert!(!w.analyze()["F.pm"].issues().is_empty());
    }
}

#[test]
fn callbacks_and_union_results_check_the_returned_tuple_in_place() {
    let mut w = Workspace::default();
    w.insert(
        "Flow.pt",
        r#"package Flow;
        def Input: Type = +{ request.id: Str, request.trace?: Bool };
        def Result: Type = TupleRef<Int, Str> | TupleRef<Int, Int> | (Int) -> Str;
        sub run($f: [Pure](Input) -> Result): Int;
    "#
        .into(),
    );
    let src = "use Flow; Flow::run(sub { my $r=shift; [1,$r->{'request.id'}] });";
    w.insert("use.pl", src.into());
    let report = w.analyze();
    for r in report.values() {
        assert!(r.issues().is_empty(), "{:?}", r.issues());
    }
    for (bad, code) in [
        (src.replace("request.id", "request.typo"), "UnknownField"),
        (src.replace("[1,", "['bad',"), "TypeMismatch"),
    ] {
        w.insert("use.pl", bad);
        assert!(
            w.analyze()["use.pl"]
                .issues()
                .iter()
                .any(|d| d.code == code)
        );
    }
    w.insert(
        "Flow.pt",
        "package Flow; def In: Type = +{ request..key: Str };".into(),
    );
    assert!(
        w.analyze()["Flow.pt"]
            .issues()
            .iter()
            .any(|d| d.code == "InvalidType")
    );
}

#[test]
fn fixed_arity_anchors_only_the_suffix_after_the_last_spread() {
    let mut w = Workspace::default();
    w.insert(
        "app.pl",
        r#"
sub triple($x:Str, $y:Str, $z:Int): Int { 1 }
triple(@ARGV, 'bad');
triple(@ARGV, 42, @ARGV, 1);
triple('x', @ARGV, 3, 'no');
triple('x', @ARGV, 1, 2, 3);
sub opt($x:Str, $y:Int=0): Int { 1 }
opt(@ARGV, 'ok');
"#
        .into(),
    );
    let reports = w.analyze();
    let issues = reports["app.pl"].issues();
    let inputs: Vec<_> = issues
        .iter()
        .filter(|i| i.code == "TypeMismatch")
        .map(|i| i.message.as_str())
        .collect();
    assert_eq!(inputs.len(), 3, "{issues:?}");
    assert_eq!(
        inputs
            .iter()
            .filter(|s| s.contains("argument 3 of triple"))
            .count(),
        2
    );
    assert_eq!(
        issues.iter().filter(|i| i.code == "ArityMismatch").count(),
        1
    );
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.message.contains("list expansion"))
            .count(),
        5
    );
}

#[test]
fn argument_copies_preserve_positions_without_sharing_array_mutations() {
    let mut w = Workspace::default();
    w.insert(
        "Rows.pt",
        r#"
package Rows;
sub copy($kind: Str, $id: Int, $note: Str = undef): Void;
sub relay($kind: Str, $id: Int, @items: Str): Void;
"#
        .into(),
    );
    w.insert(
        "Rows.pm",
        r#"
package Rows;
sub copy {
    my $kind = shift;
    my ($id, $note, $absent) = my @copy = @_;
    my @second = @copy;
    my $taken = shift @second;
    my ($next) = @second;
    my ($retained) = @copy;
    $copy[0] = 'changed';
    my ($after) = @copy;
    my ($source) = @_;
}
sub relay {
    my @args;
    my ($tag, $count, $item) = @args = @_;
    my ($again, $size, @tail) = @args;
    my $n = (@args = @_);
}
"#
        .into(),
    );
    let reports = w.analyze();
    let report = &reports["Rows.pm"];
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    for (name, expected) in [
        ("$id", "Int"),
        ("$note", "Str | Undef"),
        ("$absent", "Undef"),
        ("$taken", "Int"),
        ("$next", "Str | Undef"),
        ("$retained", "Int"),
        ("$source", "Int"),
        ("$tag", "Str"),
        ("$count", "Int"),
        ("$item", "Str | Undef"),
        ("$again", "Str"),
        ("$size", "Int"),
        ("@tail", "Array<Str>"),
        ("$n", "Int"),
    ] {
        inferred(report, name, expected);
    }
    let after = report
        .symbols()
        .iter()
        .find(|s| s.declaration && s.name == "$after")
        .unwrap();
    assert!(after.notation().contains("Str"));
}
