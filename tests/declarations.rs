#[path = "common/command.rs"]
mod command;
use kataron::{Certificates, Workspace};
use std::{fs, process::Command};

const APP: &str = r#"use v5.40;
use Kataron;
def Id: Type = Int;
def Pair<a: Type, b: Type>: Type = +{ first: a, second: b };
def Positive: Type = Id { $_ > 0 };
data Key = Key(Id);
data Choice<a: Type, b: Type> = Both(Pair<a, b>) | Neither;
def Audit: Effect = axiom();
def Network: Effect = axiom();
impl Printable<Int> = axiom();
impl<A: Type> Printable<ArrayRef<A>> = axiom() where Printable<A>;
impl Offline<Audit> = axiom();
impl<E: Effect> Safe<E> = axiom() where Offline<E>;
def proof1: Printable<ArrayRef<Int>> = auto_prove(); def proof2: Safe<Audit> = auto_prove();
def proof3: IsSubset<Audit, Audit | Network> = auto_prove();
def proof4: IsSubtype<Pair<Id, Str>, +{ first: Int }> = auto_prove();
sub copy_id($x: Id): Id { $x }
my $n: Positive = 42; say copy_id($n);
"#;

#[test]
fn inline_declarations_agree_with_execution_and_proof_replay() {
    let dir = std::env::temp_dir().join(format!("kataron-decls-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let script = dir.join("app.pl");
    fs::write(&script, APP).unwrap();
    let cli = env!("CARGO_BIN_EXE_kataron");
    let output = Command::new(cli)
        .current_dir(&dir)
        .arg("run")
        .arg(&script)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"42\n");
    let mut w = Workspace::default();
    w.insert("app.pl", APP.into());
    let report = &w.analyze()["app.pl"];
    assert!(report.issues().is_empty(), "{report:?}");
    assert_eq!(report.evidence().len(), 5);
    assert_eq!(report.evidence()[4].goal, "main::copy_id [Pure]");
    for proof in &report.evidence()[..4] {
        assert!(APP[proof.span.clone()].starts_with("def "));
    }
    let proofs = Certificates::from([("app.pl".into(), report.evidence().to_vec())]);
    assert!(
        w.verify_sources(&proofs).unwrap()["app.pl"]
            .issues()
            .is_empty()
    );
    w.insert("app.pl", APP.replace("Printable<Int>", "Printable<Str>"));
    assert!(
        !w.verify_sources(&proofs).unwrap()["app.pl"]
            .issues()
            .is_empty()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn perl_text_is_inert_and_coordinates_are_original() {
    let src = r#"use Kataron;
my $q = q{
def Ghost: Type = Str;
def proof5: IsSubtype<Int, Str> = auto_prove();
};
my $multiline = '
impl Printable<Num> = axiom();
impl Printable<Int> = axiom();
';
my $s = <<'END';
impl Printable<Int> = axiom();
END
=pod

def proof6: IsSubtype<Int, Str> = auto_prove();

=cut

def Row: Type = +{
    id: Int, # 日本語 ;
    text: Str
};
def proof7: IsSubtype<Row, +{ id: Int }> = auto_prove();
def proof8: Printable<Int> = auto_prove();
my $note = '水😀'; my $id: Int = 'bad';
__DATA__
def proof9: IsSubtype<Int, Str> = auto_prove();
"#;
    let mut w = Workspace::default();
    w.insert("x", src.into());
    let report = &w.analyze()["x"];
    assert_eq!(report.evidence().len(), 1, "{report:?}");
    assert_eq!(
        report.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["Unproven", "TypeMismatch"]
    );
    assert_eq!(&src[report.issues()[1].span.clone()], "'bad'");
    let doc = w.docs.get_mut("x").unwrap();
    let at = src.find("'bad'").unwrap();
    assert_eq!(
        doc.position(at).1,
        "my $note = '水😀'; my $id: Int = ".encode_utf16().count()
    );
    doc.replace(at..at + 5, "1");
    assert_eq!(w.analyze()["x"].issues().len(), 1);
}

#[test]
fn provider_edits_invalidate_other_files() {
    let mut w = Workspace::default();
    w.insert("p.pm", "impl Printable<Int> = axiom();".into());
    w.insert(
        "c.pl",
        "use Kataron; def proof10: Printable<Int> = auto_prove();".into(),
    );
    let mut snap = w.snapshot();
    assert!(snap.reports()["c.pl"].issues().is_empty());
    w.insert("p.pm", "impl Printable<Str> = axiom();".into());
    assert!(!snap.update(&w, "p.pm"));
    assert_eq!(snap.reports()["c.pl"].issues()[0].code, "Unproven");
}

#[test]
fn bad_rules_cannot_establish_evidence() {
    for bad in [
        "impl<A: Type> Printable<A> = axiom() where Other<B>;",
        "impl IsSubtype<Int, Str> = axiom();",
        "impl<A: Type> Printable<ArrayRef<A>> = axiom() where Missing<Bad>;",
        "impl Readable<Unknown> = axiom();",
        "impl<A: Type, A: Type> Printable<A> = axiom();",
    ] {
        let mut w = Workspace::default();
        w.insert("x", format!("use Kataron; {bad}"));
        let r = w.analyze();
        assert!(
            r["x"].issues().iter().any(|i| i.code == "InvalidRule"),
            "{bad}"
        );
        assert!(r["x"].evidence().is_empty());
    }
}
#[test]
fn one_syntax_in_all_blocks_and_materialized_providers() {
    let src = r#"use v5.40;
use Kataron;
BEGIN {
    my $name = 'Generated';
    my $base = 'Int';
    def $name: Type = $base;
    for my $item (qw(Int Str)) {
        impl Printable<$item> = axiom();
    }
}
UNITCHECK {
    def Local: Type = Int;
    impl<A: Type> Printable<ArrayRef<A>> = axiom() where Printable<A>;
}
{
    data Choice<A: Type> = Found(A) | Missing;
    def check: IsSubtype<Generated, Num> = auto_prove();
}
sub fetch($id: Generated): Local {
    def Count: Type = Int;
    def print_int: Printable<ArrayRef<Int>> = auto_prove();
    say $id;
    $id
}
sub run[IO]($id: Generated): Count { fetch($id) }
run(41);
"#;
    let mut w = Workspace::default();
    w.insert("app.pl", src.into());
    assert!(
        w.analyze()["app.pl"]
            .issues()
            .iter()
            .any(|i| i.code == "Unchecked")
    );
    let frozen = command::ok("materialize", src);
    w.insert("app.pl", frozen.clone());
    let r = &w.analyze()["app.pl"];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    assert!(
        r.evidence()
            .iter()
            .any(|p| p.goal == "Printable<ArrayRef<Int>>")
    );
    assert!(r.evidence().iter().any(|p| p.goal == "IsSubtype<Int, Num>"));
    w.insert("app.pl", frozen.replace("[IO]", "[Pure]"));
    assert_eq!(w.analyze()["app.pl"].issues()[0].code, "EffectMismatch");
}
