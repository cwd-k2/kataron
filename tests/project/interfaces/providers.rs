use super::inferred;
use kataron::Workspace;
use std::{path::Path, process::Command};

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
        serde_json::from_str(include_str!("../../fixtures/ext/catalog.types.json")).unwrap();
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
    w.insert(
        "app.pl",
        include_str!("../../fixtures/ext/catalog.pl").into(),
    );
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
fn database_rows_keep_missing_values_and_effects() {
    let mut w = Workspace::default();
    kataron_project::load(&mut w, Path::new("ext/lib")).unwrap();
    w.insert(
        "app.pl",
        include_str!("../../fixtures/ext/database.pl").into(),
    );
    let reports = w.analyze();
    let expected: std::collections::BTreeMap<String, String> =
        serde_json::from_str(include_str!("../../fixtures/ext/database.types.json")).unwrap();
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
fn path_class_preserves_receiver_changes_and_rejects_null_components() {
    let mut w = Workspace::default();
    for (file, src) in [
        (
            "Path/Class.pt",
            include_str!("../../../ext/lib/Path/Class.pt"),
        ),
        (
            "Path/Class/Dir.pt",
            include_str!("../../../ext/lib/Path/Class/Dir.pt"),
        ),
        (
            "Path/Class/File.pt",
            include_str!("../../../ext/lib/Path/Class/File.pt"),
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
