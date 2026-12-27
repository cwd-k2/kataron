use super::*;

#[test]
fn reject_malformed_or_conflicting_standard_definitions() {
    let mut lib = Library::new();
    let source = "package Sample; sub output[IO](@items: Any): Bool;";
    load(source, &mut lib).unwrap();
    for bad in [
        "package Sample; sub f($x: Str): Str;",
        "package Sample; sub f[IO]($x): Bool;",
        "package Sample; sub f[IO](): Missing;",
        "package Sample; sub f[IO](): Str { 'bad' }",
        source,
    ] {
        assert!(load(bad, &mut lib).is_err(), "{bad}");
    }
    for bad in [
        "BEGIN { add_fact('missing', [qw(text_list absent)]); }",
        "BEGIN { add_fact('bad slot', [qw(text_at 2 output)]); }",
        "BEGIN { add_fact('unknown', [qw(typo output)]); }",
        "BEGIN { add_fact('computed', [qw(text_list output), dynamic()]); }",
        "BEGIN { add_fact('a', [qw(text_list output)]); add_fact('b', [qw(edit_text output)]); }",
    ] {
        assert!(rules::lower(bad, &mut lib.clone()).is_err(), "{bad}");
    }
}

// Exercise name resolution, not runtime behavior. Never execute the generated
// source (it contains process, filesystem, network and IPC operations).
#[test]
fn all_declared_calls_resolve_with_and_without_core_qualification() {
    let mut source = String::from("use v5.40;\n");
    let mut pairs = vec![];
    for (&name, b) in LIB.iter() {
        if b.eval == Evaluation::FileTest {
            source.push_str(&format!("sub file_{} {{ {name} 'path' }}\n", &name[1..]));
            continue;
        }
        let args = match b.eval {
            Evaluation::AttachClass => "+{}, 'Example'".into(),
            Evaluation::DecodeLayout => "'C', 'x'".into(),
            Evaluation::ReplaceRange | Evaluation::Insert { .. } => "@items".into(),
            Evaluation::Delete => "$hash{key}".into(),
            Evaluation::Pair | Evaluation::Keys | Evaluation::Values => "%hash".into(),
            _ => vec!["1"; b.min].join(", "),
        };
        let setup = match b.eval {
            Evaluation::ReplaceRange | Evaluation::Insert { .. } => "my @items=(1,2);",
            Evaluation::Delete | Evaluation::Pair | Evaluation::Keys | Evaluation::Values => {
                "my %hash=(key=>1);"
            }
            _ => "",
        };
        for (form, call) in [
            ("call", format!("{name}({args})")),
            ("bare", name.to_owned()),
        ] {
            if form == "bare" && b.min > 0 {
                continue;
            }
            let id = format!("{form}_{name}");
            source.push_str(&format!(
                "sub plain_{id} {{ {setup} {call}; }}\nsub core_{id} {{ {setup} CORE::{call}; }}\n"
            ));
            pairs.push(id);
        }
    }
    let mut ws = crate::Workspace::default();
    ws.insert("audit.pl", source);
    let report = ws.analyze().remove("audit.pl").unwrap();
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    let types: BTreeMap<_, _> = report
        .symbols()
        .iter()
        .filter(|s| s.declaration)
        .map(|s| (&s.name, s.notation()))
        .collect();
    for id in pairs {
        assert_eq!(
            types[&format!("plain_{id}")],
            types[&format!("core_{id}")],
            "{id}"
        );
    }
    for (&name, b) in LIB.iter().filter(|(_, b)| b.eval == Evaluation::FileTest) {
        assert_eq!(
            types[&format!("file_{}", &name[1..])],
            format!("[IO]() -> {}", b.sig.ret)
        );
    }
}
