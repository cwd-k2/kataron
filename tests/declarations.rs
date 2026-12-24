use kataron::{Certificates, Workspace};
use std::{fs, process::Command};

const APP: &str = r#"use v5.40;
use Kataron -check, -runtime;
type Id = Int;
type Pair(a, b) = {first: a, second: b};
refine Positive = Id where sub ($n) { $n > 0 };
newtype Key = Id;
data Choice(a, b) = Both(Pair(a,b)) | Neither;
effect Audit, Network;
instance Printable(Int);
instance Printable([a]) where Printable(a);
instance Offline(![Audit]);
instance Safe(!e) where Offline(!e);
fact Seed = edge(source, tree);
rule Direct = path(?x, ?y) where edge(?x, ?y);
goal path(source, tree);
prove Printable([Int]); prove Safe(![Audit]);
prove ![Audit] <: ![Audit, Network];
prove Pair(Id, Str) <: {first: Int};
sub copy_id :T(Id -> Id) ($x) { $x }
say copy_id(Positive(42));
"#;

#[test]
fn standalone_proofs_and_perl_registrations_agree() {
    let dir = std::env::temp_dir().join(format!("kataron-decls-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let script = dir.join("app.pl");
    fs::write(&script, APP).unwrap();
    let cli = env!("CARGO_BIN_EXE_kataron-check");
    let output = Command::new("perl")
        .current_dir(&dir)
        .arg(concat!("-I", env!("CARGO_MANIFEST_DIR"), "/blib/arch"))
        .arg(concat!("-I", env!("CARGO_MANIFEST_DIR"), "/lib"))
        .arg(&script)
        .env("KATARON_CHECK_BIN", cli)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"42\n");
    let mut w = Workspace::default();
    w.insert("app.pl", APP.into());
    let report = &w.analyze()["app.pl"];
    assert!(report.issues.is_empty(), "{report:?}");
    assert_eq!(report.evidence.len(), 5);
    assert_eq!(report.evidence[4].goal, "main::copy_id [Pure]");
    for proof in &report.evidence[..4] {
        assert!(APP[proof.span.clone()].starts_with("prove "));
    }
    let proofs = Certificates::from([("app.pl".into(), report.evidence.clone())]);
    assert!(
        w.verify_sources(&proofs).unwrap()["app.pl"]
            .issues
            .is_empty()
    );
    w.insert("app.pl", APP.replace("Printable(Int)", "Printable(Str)"));
    assert!(
        !w.verify_sources(&proofs).unwrap()["app.pl"]
            .issues
            .is_empty()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn perl_text_is_inert_and_coordinates_are_original() {
    let src = r#"use Kataron;
my $q = q{
type Ghost = Str;
prove Int <: Str;
};
my $multiline = '
instance Printable(Num);
instance Printable(Int);
';
my $s = <<'END';
instance Printable(Int);
END
=pod

prove Int <: Str;

=cut

type Row = {
    id: Int, # 日本語 ;
    text: Str
};
prove Row <: {id: Int};
prove Printable(Int);
my $note = '水😀'; my $id :T(Int) = 'bad';
__DATA__
prove Int <: Str;
"#;
    let mut w = Workspace::default();
    w.insert("x", src.into());
    let report = &w.analyze()["x"];
    assert_eq!(report.evidence.len(), 1, "{report:?}");
    assert_eq!(
        report.issues.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["Unproven", "TypeMismatch"]
    );
    assert_eq!(&src[report.issues[1].span.clone()], "'bad'");
    let doc = w.docs.get_mut("x").unwrap();
    let at = src.find("'bad'").unwrap();
    assert_eq!(
        doc.position(at).1,
        "my $note = '水😀'; my $id :T(Int) = "
            .encode_utf16()
            .count()
    );
    doc.replace(at..at + 5, "1");
    assert_eq!(w.analyze()["x"].issues.len(), 1);
}

#[test]
fn provider_edits_invalidate_other_files() {
    let mut w = Workspace::default();
    w.insert(
        "p.pm",
        "use Kataron::Rules qw(instance); instance Printable(Int);".into(),
    );
    w.insert("c.pl", "use Kataron; prove Printable(Int);".into());
    let mut snap = w.snapshot();
    assert!(snap.reports["c.pl"].issues.is_empty());
    w.insert(
        "p.pm",
        "use Kataron::Rules qw(instance); instance Printable(Str);".into(),
    );
    assert!(!snap.update(&w, "p.pm"));
    assert_eq!(snap.reports["c.pl"].issues[0].code, "Unproven");
}

#[test]
fn bad_rules_cannot_establish_evidence() {
    for bad in [
        "instance Printable(a) where Other(b);",
        "rule Unsafe = call(x);",
        "fact Bad = has(?x);",
        "goal missing(x);",
        "effect IO, bad;",
    ] {
        let mut w = Workspace::default();
        w.insert("x", format!("use Kataron; {bad}"));
        assert_eq!(w.analyze()["x"].issues[0].code, "InvalidRule", "{bad}");
    }
}

#[test]
fn one_syntax_in_all_blocks_and_live_providers_match_saved_rules() {
    let src = r#"use v5.40;
use Kataron -check, -runtime;
use Kataron::Rules qw(write_rules);
BEGIN {
    my $name = 'Generated';
    my $base = 'Int';
    type $name = $base;
    for my $item (qw(Int Str)) {
        instance Printable($item);
    }
    my $label = 'RemoteRead';
    effect $label;
    rule Fetch = emits($label) where call(main::fetch);
}
UNITCHECK {
    type Local = Int;
    instance Printable([a]) where Printable(a);
}
{
    data Choice(a) = Found(a) | Missing;
    prove Generated <: Num;
}
sub fetch :T(Generated -> Local ![]) ($id) {
    type Count = Int;
    prove Printable([Int]);
    $id
}
sub run :T(Generated -> Count ![RemoteRead]) ($id) { fetch($id) }
say run(41);
END { write_rules($ARGV[0]) }
"#;
    let dir = std::env::temp_dir().join(format!("kataron-blocks-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let script = dir.join("app.pl");
    let manifest = dir.join("rules.json");
    fs::write(&script, src).unwrap();
    let out = Command::new("perl")
        .current_dir(&dir)
        .arg(concat!("-I", env!("CARGO_MANIFEST_DIR"), "/blib/arch"))
        .arg(concat!("-I", env!("CARGO_MANIFEST_DIR"), "/lib"))
        .arg(&script)
        .arg(&manifest)
        .env("KATARON_CHECK_BIN", env!("CARGO_BIN_EXE_kataron-check"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"41\n");
    let mut w = Workspace::default();
    w.set_rules(kataron::rules::Rules::load(&manifest).unwrap());
    w.insert("app.pl", src.into());
    let r = &w.analyze()["app.pl"];
    assert!(r.issues.is_empty(), "{r:?}");
    assert!(
        r.evidence
            .iter()
            .any(|p| p.goal == "Printable<ArrayRef<Int>>")
    );
    assert!(r.evidence.iter().any(|p| p.goal == "IsSubtype<Int, Num>"));
    w.insert("app.pl", src.replace("![RemoteRead]", "![]"));
    assert_eq!(w.analyze()["app.pl"].issues[0].code, "EffectMismatch");
    fs::remove_dir_all(dir).unwrap();
}
