#[path = "../common/programs.rs"]
mod programs;
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};
#[path = "../common/command.rs"]
mod command;
use command::{cli, ok};
#[test]
fn expanding_recursive_parameters_fail_without_partial_output() {
    let src = "use Kataron; package Bush { def __PACKAGE__<T: Type>: Type { next: Bush<TupleRef<T,T>> } } sub visit($x: Bush<Int>): Int { 1 }";
    let out = cli("emit", src);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("runtime type expansion limit"));
}
#[test]
fn all_reference_fragments_run() {
    for (i, mut program) in programs::reference().into_iter().enumerate() {
        if i == 14 {
            program = ok("materialize", &program);
            assert!(program.contains("def RequestId: Type = Int"));
            assert!(program.contains("impl IsSerializable<Bool>"));
            program += "\nmy $x: RequestId=42; say $x;";
            ok("check --strict", &program);
        }
        let output = ok("run", &program);
        if i == 6 {
            assert_eq!(output, "n=42\n")
        }
        if i == 14 {
            assert_eq!(output, "42\n")
        }
    }
}
#[test]
fn executable_contracts() {
    let program = r#"use v5.40;
    sub identity<T: Type>[Pure]($x: T): T { $x }
    sub pair[Pure]($x:Int):Tuple<Int,Str>{return ($x,'ok')}
    my ($i,$s) = pair(identity(42)); say "$i:$s";"#;
    assert_eq!(ok("run", program), "42:ok\n");
    assert!(!ok("emit", program).contains("identity return"));
    let err = cli(
        "run",
        r#"sub positive[Pure]($n: Int): Int {$n} say positive(eval q{'bad'});"#,
    );
    assert!(!err.status.success());
    assert!(String::from_utf8_lossy(&err.stderr).contains("expected Int"));
    assert_eq!(
        ok(
            "run",
            r#"def Show<T: Type>: Type=+{display:[Pure](T) -> Str}; impl Show<Int> = +{display=>sub[Pure]($x:Int):Str{"n=$x"}}; my $d=resolve<Show<Int>>(); say $d->{display}->(42);"#
        ),
        "n=42\n"
    );
}
#[test]
fn check_format_and_emit_are_pure() {
    let s =
        "BEGIN {die 'ran application'} sub f<T:Type>($a:T,$b:Int):T { $a } my $str='abc:def,ghi';";
    let fmt = ok("fmt", s);
    assert!(fmt.contains("f<T: Type>($a: T,$b: Int): T"));
    assert!(fmt.contains("'abc:def,ghi'"));
    assert_eq!(ok("fmt", &fmt), fmt);
    ok("emit", s);
    ok("check --types", s);
}

#[test]
fn local_modules_use_their_own_contracts() {
    let mut ws = kataron::Workspace::default();
    ws.insert(
        "Types.pm",
        "package Local::Types; our @EXPORT_OK=qw(Id); def Id: Type=Int; 1;".into(),
    );
    ws.insert("Lib.pm","package Lib; use Local::Types qw(Id); use Exporter 'import'; our @EXPORT_OK=qw(twice); sub twice[Pure]($x:Id):Id{$x*2} 1;".into());
    ws.insert("app.pl", "use Lib qw(twice); say twice(21);".into());
    let program = kataron_emit::emit_checked_perl(&ws, "app.pl", false).unwrap();
    let out = run_emitted(&program);
    assert_eq!(out.stdout, b"42\n");
}

fn run_emitted(program: &str) -> Output {
    let mut process = Command::new("perl")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    process
        .stdin
        .take()
        .unwrap()
        .write_all(program.as_bytes())
        .unwrap();
    let out = process.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}
#[test]
fn unchecked_boundaries_are_guarded() {
    for (src, msg) in [
        (
            "sub apply($cb:[Pure](Int) -> Int):Int { $cb->(1) } say apply(eval q{sub { 'oops' }});",
            "callback result expected Int",
        ),
        (
            "my $r:+{n:Int}=+{n=>1}; my $s=$r; $s->{n}=eval q{'bad'};",
            "element assignment expected Int",
        ),
        (
            r"my $x:Int=1; my $r=\$x; $$r=eval q{'bad'};",
            "element assignment expected Int",
        ),
    ] {
        let out = cli("run", src);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && stderr.contains(msg),
            "{src}: {stderr}"
        );
    }
}
#[test]
fn dictionary_inference() {
    let head = "def Id<T: Type>: Type=+{run:[Pure](T) -> T}; impl<T: Type> Id<T> = +{run=>sub[Pure]($x:T):T{$x}}; ";
    let src = format!("{head} my $d=resolve<Id<Int>>(); say $d->{{run}}->(42);");
    assert_eq!(ok("run", &src), "42\n");
    let bad = format!("{head} impl Id<Int> = +{{run=>sub[Pure]($x:Int):Int{{$x}}}};");
    assert!(!cli("check --strict", &bad).status.success());
}
#[test]
fn guarded_forwarding() {
    let source = "sub id($x:Int):Int{$x} sub proxy($x:Int):Int{return id($x)} say proxy(42);";
    assert_eq!(ok("run", source), "42\n");
    assert!(ok("emit", source).contains("== \\&main::id"));
    let changed = format!("{source} {{local *id=sub {{'oops'}}; say proxy(1)}}");
    let out = cli("run", &changed);
    assert!(String::from_utf8_lossy(&out.stderr).contains("proxy return expected Int"));
    assert_eq!(
        ok(
            "run",
            "sub copy<F: Type -> Type,T: Type>($x:F<T>):F<T>{$x} say copy([42])->[0];"
        ),
        "42\n"
    );
}
#[test]
fn run_preserves_arguments_and_input() {
    let path = std::env::temp_dir().join(format!("kataron-io-{}.pl", std::process::id()));
    std::fs::write(
        &path,
        "my $value: Int = 40; print $ARGV[0], $value, scalar <STDIN>;",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("run")
        .arg(&path)
        .args(["--", "-ok "])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"2\n").unwrap();
    let out = child.wait_with_output().unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(out.stdout, b"-ok 402\n");
}
#[test]
fn shipped_programs() {
    for &(file, expected) in programs::PROGRAMS {
        let out = Command::new(env!("CARGO_BIN_EXE_kataron"))
            .args([
                "run",
                "--strict",
                "--root",
                "example",
                "--rules",
                "example/extension/kataron.rules.pt",
                &format!("example/{file}.pl"),
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success() && out.stdout == expected.as_bytes(),
            "{file} {out:?}"
        );
    }
}
#[test]
fn manual_and_readme() {
    ok(
        "run",
        include_str!("../../README.md")
            .split("```perl\n")
            .nth(1)
            .unwrap()
            .split("```")
            .next()
            .unwrap(),
    );
    for page in [
        "index",
        "guide-ja",
        "reference/magic",
        "reference/types",
        "reference/generics",
        "reference/constraints",
        "reference/effects",
    ] {
        let source = std::fs::read_to_string(format!("docs/{page}.md")).unwrap();
        for code in source
            .split("```kataron\n")
            .skip(1)
            .map(|s| s.split("```").next().unwrap())
        {
            ok("check --strict", code);
            ok("run", code);
        }
    }
    let mut w = kataron::Workspace::default();
    for (file, src) in ["Types.pm", "app.pl"].into_iter().zip(
        include_str!("../../docs/reference/extensions.md")
            .split("```kataron\n")
            .skip(1),
    ) {
        w.insert(file, src.split("```").next().unwrap().to_string());
    }
    kataron_emit::emit_checked_perl(&w, "app.pl", false).unwrap();
}

#[test]
fn literal_imports_keep_values_when_type_names_are_erased() {
    for names in ["'Id', 'twice'", "qw(Id twice)", "('Id', 'twice')"] {
        let mut ws = kataron::Workspace::default();
        ws.insert("Local.pm", "package Local; use Exporter 'import'; our @EXPORT_OK=qw(Id twice); def Id: Type=Int; sub twice($x:Id):Id { $x*2 } 1;".into());
        ws.insert(
            "app.pl",
            format!("use Local {names}; my $i: Id=twice(21); say $i;"),
        );
        let program = kataron_emit::emit_checked_perl(&ws, "app.pl", false).unwrap();
        assert!(program.contains("use Local ('twice')"), "{names}");
        let output = run_emitted(&program);
        assert_eq!(output.stdout, b"42\n");
    }
}

#[test]
fn standalone_static_imports_do_not_load_perl_implementations() {
    let mut ws = kataron::Workspace::default();
    let library = "package Local::Math; our @EXPORT_OK = qw(double choose); def double($n: Int): Int = $n * 2; def choose($n: Int): Type { if ($n == 42) { Int } else { Str } }";
    let app = "use Local::Math qw(double choose); def Answer = choose(double(21)); my $answer: Answer = 42; say $answer;";
    ws.insert("Local/Math.pt", library.into());
    ws.insert("app.pl", app.into());
    let emit =
        |ws: &kataron::Workspace| kataron_emit::emit_checked_perl(ws, "app.pl", true).unwrap();
    let program = emit(&ws);
    assert!(!program.contains("use Local::Math"));
    assert_eq!(run_emitted(&program).stdout, b"42\n");

    ws.insert("Local/Math.pt", library.replace("EXPORT_OK", "EXPORT"));
    ws.insert("app.pl", app.replace(" qw(double choose)", ""));
    assert_eq!(run_emitted(&emit(&ws)).stdout, b"42\n");
    ws.insert(
        "app.pl",
        app.replace("use Local::Math", "use Local::Math (); use Local::Math"),
    );
    assert!(emit(&ws).contains("use Local::Math ()"));
    ws.insert(
        "app.pl",
        app.replace("Local::Math qw", "Local::Math 1.00 qw"),
    );
    assert!(emit(&ws).contains("use Local::Math 1.00 ()"));
    ws.insert("app.pl", app.into());
    ws.insert("Local/Math.pt", format!("{library} sub init[Pure](): Int;"));
    assert!(emit(&ws).contains("use Local::Math ()"));
    ws.insert("Local/Math.pt", library.into());
    ws.insert(
        "Local/Math.pm",
        "package Local::Math; say 'loaded'; 1;".into(),
    );
    let program = emit(&ws);
    assert!(program.contains("use Local::Math ()"));
    assert_eq!(run_emitted(&program).stdout, b"loaded\n42\n");
}

#[test]
fn computed_record_types_are_erased_and_dictionary_aliases_stay_callable() {
    let program = r#"use v5.40;
def choose($t: Type): Type { if (intrinsic::same_type($t, Int)) { Str } else { Bool } }
def Box<T: Type> = +{ value: choose(T) };
def Show<T: Type> = +{ display: [Pure](T) -> Str };
def printer: Show<Int> = +{ display => sub[Pure]($n: Int): Str { "n=$n" } };
def alias: Show<Int> = printer;
impl Show<Int> = alias;
my $dict = resolve<Show<Int>>();
my $box: Box<Int> = +{ value => $dict->{display}->(42) };
say $box->{value};"#;
    let emitted = ok("emit", program);
    assert!(!emitted.contains("sub Box"));
    assert!(!emitted.contains("choose(T)"));
    assert_eq!(ok("run", program), "n=42\n");
}

#[test]
fn invalid_interface_diagnostics_use_the_original_buffer() {
    let mut ws = kataron::Workspace::default();
    ws.insert("app.pl", "use Broken ();".into());
    ws.insert("Broken.pt", "package Broken;\n# 水\nprint 1;\n".into());
    let err = kataron_emit::emit_checked_perl(&ws, "app.pl", true).unwrap_err();
    assert!(err.starts_with("Broken.pt:3 [InvalidInterface]"), "{err}");
}

#[test]
fn standalone_lessons_run_with_only_the_documented_imports() {
    for &(file, expected) in programs::LESSONS {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kataron"));
        command.args(["run", "--strict", "--no-project-rules"]);
        if let Some(root) = programs::lesson_root(file) {
            command.args(["--root", root]);
        }
        let out = command.arg(format!("example/{file}.pl")).output().unwrap();
        assert!(
            out.status.success() && out.stdout == expected.as_bytes(),
            "{file} {out:?}"
        );
    }
}

#[test]
fn each_lesson_has_an_output_check() {
    for dir in [
        "static",
        "language",
        "modules",
        "inference",
        "runtime",
        "editor",
    ] {
        for entry in std::fs::read_dir(format!("example/{dir}")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "pl") {
                let name = path.strip_prefix("example").unwrap().with_extension("");
                assert!(
                    programs::LESSONS
                        .iter()
                        .any(|(file, _)| name == std::path::Path::new(file)),
                    "missing expected output for {}",
                    path.display()
                );
            }
        }
    }
}
