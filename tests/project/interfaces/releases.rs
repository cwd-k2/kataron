use super::inferred;
use kataron::Workspace;
use std::process::Command;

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
