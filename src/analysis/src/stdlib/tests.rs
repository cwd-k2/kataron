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
        "BEGIN { add_rule('missing', [qw(builtin absent)], [qw(list)]); }",
        "BEGIN { add_rule('bad slot', [qw(builtin output)], [qw(text_at 2)]); }",
        "BEGIN { add_rule('unknown', [qw(builtin output)], [qw(typo)]); }",
        "BEGIN { add_fact('computed', [qw(text_list output), dynamic()]); }",
        "BEGIN { add_rule('a', [qw(builtin output)], [qw(text_list)]); add_rule('b', [qw(builtin output)], [qw(edit_text)]); }",
        "BEGIN { add_rule('wrong order', [qw(builtin output)], [qw(context first)], [qw(list)]); }",
        "BEGIN { add_rule('no input', [qw(builtin output)], [qw(store)]); }",
        "BEGIN { add_rule('unfinished', [qw(builtin output)], [qw(list)]); }",
        "BEGIN { add_rule('no evidence', [qw(builtin output)], [qw(on_hit defined)]); }",
        "BEGIN { add_fact('overlap', [qw(field layout xx Str take 2)]); }",
        "BEGIN { add_fact('zero', [qw(field layout x Str repeat 0)]); }",
    ] {
        assert!(rules::lower(bad, &mut lib.clone()).is_err(), "{bad}");
    }
}

#[test]
fn composition_is_independent_of_the_declared_name() {
    let mut lib = Library::new();
    load(
        "package Sample; sub decode[Pure]($fmt: Str, $data: Str): Any;",
        &mut lib,
    )
    .unwrap();
    let program = "BEGIN {
        add_rule('decode', [qw(builtin decode)], [qw(bytes 2)], [qw(scan custom 1)], [qw(reverse)], [qw(context last)]);
        add_fact('custom', [qw(field custom Y Bool repeat 3)]);
    }";
    for invalid in [
        "BEGIN { add_rule('a', [qw(builtin decode)], [qw(bytes 2)], [qw(scan custom 1)], [qw(context last)]); }",
        "BEGIN { add_rule('a', [qw(builtin decode)], [qw(array 1)], [qw(number 1)]); }",
    ] {
        assert!(rules::lower(invalid, &mut lib.clone()).is_err());
    }
    rules::lower(program, &mut lib).unwrap();
    let [
        Step::Bytes(1),
        Step::Scan(fields, 0),
        Step::Reverse,
        Step::Context(Projection::Last),
    ] = lib["decode"].plan.steps.as_slice()
    else {
        panic!("unexpected plan")
    };
    assert_eq!(fields[&'Y'].ty, Ty::Bool);
    assert!(matches!(fields[&'Y'].unit, Unit::Repeat(3)));
}

// Exercise name resolution, not runtime behavior. Never execute the generated
// source (it contains process, filesystem, network and IPC operations).
#[test]
fn all_declared_calls_resolve_with_and_without_core_qualification() {
    let mut source = String::from("use v5.40;\n");
    let mut pairs = vec![];
    for (key, b) in LIB.iter().filter(|(k, _)| !k.contains("::")) {
        let name = key.as_str();
        if let Some(letter) = name.strip_prefix('-') {
            source.push_str(&format!("sub file_{letter} {{ {name} 'path' }}\n"));
            continue;
        }
        let args = match b.plan.eval {
            Evaluation::AttachClass => "+{}, 'Example'".into(),
            Evaluation::Location => "$target".into(),
            _ if b.plan.steps.iter().any(|s| matches!(s, Step::Scan(..))) => "'C', 'x'".into(),
            Evaluation::Array | Evaluation::Insert { .. } => "@items".into(),
            Evaluation::Delete => "$hash{key}".into(),
            Evaluation::Container => "%hash".into(),
            _ => vec!["1"; b.min].join(", "),
        };
        let setup = match b.plan.eval {
            Evaluation::Location => "my $target = 42;",
            Evaluation::Array | Evaluation::Insert { .. } => "my @items=(1,2);",
            Evaluation::Delete | Evaluation::Container => "my %hash=(key=>1);",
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
            if b.plan.core_only {
                source.push_str(&format!("sub core_{id} {{ {setup} CORE::{call}; }}\n"));
                continue;
            }
            source.push_str(&format!(
                "sub plain_{id} {{ {setup} {call}; }}\nsub core_{id} {{ {setup} CORE::{call}; }}\n"
            ));
            pairs.push(id);
        }
    }
    // Keep the published audit counts in sync with the linked signatures.
    assert_eq!(pairs.iter().filter(|s| s.starts_with("call_")).count(), 189);
    assert_eq!(pairs.iter().filter(|s| s.starts_with("bare_")).count(), 91);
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
    for (name, b) in LIB.iter().filter(|(name, _)| name.starts_with('-')) {
        assert_eq!(
            types[&format!("file_{}", &name[1..])],
            format!("[IO]() -> {}", b.sig.ret)
        );
    }
}

#[test]
fn link_requires_evidence_for_each_operand_role() {
    let mut lib = Library::new();
    load("package Sample; sub edit[State]($array: Any, $offset: Any = undef, $length: Any = undef, @items: Any): Context<Any, Array<Any>>; sub options[IO](@pairs: Any): Bool;", &mut lib).unwrap();
    for bad in [
        "BEGIN { add_rule('wrong roles', [qw(builtin edit)], [qw(array 1)], [qw(number 2)], [qw(number 3)], [qw(rest 4)], [qw(cut 1 1)], [qw(fill)], [qw(store)], [qw(context last)]); }",
        "BEGIN { add_rule('unknown resource', [qw(builtin edit)], [qw(open_handle 1 Missing)]); }",
        "BEGIN { add_rule('missing type', [qw(builtin options)], [qw(write_pairs = - Int i)]); }",
        "BEGIN { add_rule('duplicate suffix', [qw(builtin options)], [qw(write_pairs = - Int i Int i Num)]); }",
    ] {
        assert!(rules::lower(bad, &mut lib.clone()).is_err(), "{bad}");
    }
    rules::lower("BEGIN { add_rule('valid', [qw(builtin edit)], [qw(array 1)], [qw(number 2)], [qw(number 3)], [qw(rest 4)], [qw(cut 2 3)], [qw(fill)], [qw(store)], [qw(context last)]); }",&mut lib).unwrap();
}
