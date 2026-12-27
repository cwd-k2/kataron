use kataron::Workspace;
use serde_json::Value;
use std::{fs, path::Path, process::Command};

#[test]
fn grouped_web_and_database_profiles_are_reproducible_offline() {
    let root = std::env::temp_dir().join(format!("kataron-profiles-{}", std::process::id()));
    let app = root.join("app");
    fs::create_dir_all(&app).unwrap();
    let bundle = root.join("bundle");
    let build = |profiles: &str| {
        Command::new("perl")
            .args([
                "tools/bin/kataron-dev",
                "bundle",
                "--profile",
                profiles,
                "--output",
            ])
            .arg(&bundle)
            .output()
            .unwrap()
    };
    assert!(!build("Web,missing").status.success());
    assert!(!bundle.exists());
    let result = build("Web,Database");
    assert!(result.status.success(), "{:?}", result);
    assert!(!build("Database").status.success());
    let lock = kataron_project::LOCK;
    let manifest = fs::read_to_string(bundle.join(lock)).unwrap();
    assert_eq!(manifest.lines().count(), 12);
    fs::write(app.join(lock), manifest).unwrap();
    for file in ["stock.pt", "stock.psgi", "web.pl", "transactions.pl"] {
        fs::copy(Path::new("tests/fixtures/ext").join(file), app.join(file)).unwrap();
    }
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_kataron"))
            .args(args)
            .current_dir(&app)
            .env_remove("PERL5LIB")
            .output()
            .unwrap()
    };
    let check = || {
        run(&[
            "check",
            "--no-project-rules",
            "--strict",
            "--json",
            "--types",
            ".",
        ])
    };
    assert!(!check().status.success());
    let prior = app.join(".kataron/interfaces/Kataron-Web/0.1.0/Hash/MultiValue.pt");
    let opaque = "package Hash::MultiValue; def __PACKAGE__<T: Type>: Type;";
    fs::create_dir_all(prior.parent().unwrap()).unwrap();
    fs::write(&prior, opaque).unwrap();
    for _ in 0..2 {
        let install = run(&["vendor-interfaces", "../bundle/catalog"]);
        assert!(install.status.success(), "{install:?}");
    }
    assert_eq!(fs::read_to_string(&prior).unwrap(), opaque);
    fs::remove_dir_all(&bundle).unwrap();
    let result = check();
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(result.status.success(), "{:?}", report["diagnostics"]);
    assert_eq!(report["files"], 16);
    assert_eq!(report["unchecked"], 0);
    assert!(report["types"].as_array().unwrap().iter().all(|s| {
        let ty = s["type"].as_str().unwrap();
        !["Unchecked", "Unknown", "Any"]
            .iter()
            .any(|fragment| ty.contains(fragment))
    }));
    let handle = app.join(".kataron/interfaces/Kataron-Database/0.1.0/DBI/st.pt");
    let bytes = fs::read(&handle).unwrap();
    fs::write(&handle, "package DBI::st;").unwrap();
    assert!(!check().status.success());
    fs::write(&handle, bytes).unwrap();
    assert_eq!(check().stdout, result.stdout);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn contextual_results_and_invalid_calls_survive_editor_repair() {
    let mut w = Workspace::default();
    kataron_project::load(&mut w, Path::new("ext/lib")).unwrap();
    let client = r#"
use DBI;
use Plack::Request;
use Plack::Util ();
my $req = Plack::Request->new(+{REQUEST_METHOD=>'POST', PATH_INFO=>'/', SCRIPT_NAME=>'', QUERY_STRING=>''});
my $upload = $req->uploads->get('file');
my $direct = $req->uploads->{file};
my @present = values %{$req->uploads};
my @files = $req->uploads->get_all('file');
my $bytes = $upload->size if defined $upload;
my $db = DBI->connect('dbi:SQLite:', '', '', +{RaiseError=>1}) // die;
my $stmt = $db->prepare('select ?') // die;
my $count = $stmt->execute(1);
my $name = $req->param('name');
my @names = $req->param('name');
my $r = $req->new_response(200);
my $body = $r->finalize;
"#;
    w.insert("client.pl", client.into());
    let mut s = w.snapshot();
    let report = &s.reports()["client.pl"];
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    for (var, ty) in [
        ("$direct", "Object<Plack::Request::Upload> | Undef"),
        ("@present", "Array<Object<Plack::Request::Upload>>"),
        ("$upload", "Object<Plack::Request::Upload> | Undef"),
        ("@files", "Array<Object<Plack::Request::Upload>>"),
        ("$count", "Int | Str | Undef"),
        ("$name", "Str | Undef"),
        ("@names", "Array<Str>"),
    ] {
        let decl = report
            .symbols()
            .iter()
            .find(|d| d.declaration && d.name == var)
            .unwrap();
        assert_eq!(decl.notation(), ty, "{var}");
    }
    for (source, wrong, code) in [
        ("REQUEST_METHOD", "REQUEST_METHDO", "MissingField"),
        ("param('name')", "param(42)", "TypeMismatch"),
        ("param('name')", "param()", "ArityMismatch"),
        ("uploads->{file}", "uploads->{[]}", "TypeMismatch"),
        (
            "my $direct = $req->uploads->{file}",
            "$req->uploads->{file} = 4",
            "TypeMismatch",
        ),
        ("new_response(200)", "new_response('ok')", "TypeMismatch"),
        ("RaiseError=>1", "RaiseError=>[]", "TypeMismatch"),
        ("prepare('select ?')", "prepare(42)", "TypeMismatch"),
        ("execute(1)", "execute(+{})", "TypeMismatch"),
        ("finalize", "nonexistent", "Unchecked"),
    ] {
        w.insert("client.pl", client.replacen(source, wrong, 1));
        s.update(&w, "client.pl");
        assert_eq!(s.reports(), &w.analyze());
        let errors = s.reports()["client.pl"].issues();
        assert!(errors.iter().any(|e| e.code == code), "{wrong} {errors:?}");
        w.insert("client.pl", client.into());
        s.update(&w, "client.pl");
        assert_eq!(s.reports(), &w.analyze());
        assert!(s.reports()["client.pl"].issues().is_empty());
    }
}
