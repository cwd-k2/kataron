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
        "BEGIN { add_rule('wrong order', [qw(builtin output)], [qw(context measured)], [qw(list)]); }",
        "BEGIN { add_rule('no input', [qw(builtin output)], [qw(store)]); }",
        "BEGIN { add_rule('unfinished', [qw(builtin output)], [qw(list)]); }",
        "BEGIN { add_rule('no evidence', [qw(builtin output)], [qw(on_hit defined)]); }",
        "BEGIN { add_fact('overlap', [qw(field layout xx Str one 2 Kataron::Operations::counted)]); }",
        "BEGIN { add_fact('zero', [qw(field layout x Str each 0 Kataron::Operations::fixed)]); }",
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
        add_rule('decode', [qw(builtin decode)], [qw(bytes 2)], [qw(scan custom 1)], [qw(transform Kataron::Operations::reversed)], [qw(context Kataron::Operations::final_item)]);
        add_fact('custom', [qw(field custom Y Bool each 3 Kataron::Operations::fixed)]);
    }";
    for invalid in [
        "BEGIN { add_rule('a', [qw(builtin decode)], [qw(bytes 2)], [qw(scan custom 1)], [qw(context Kataron::Operations::final_item)]); }",
        "BEGIN { add_rule('a', [qw(builtin decode)], [qw(array 1)], [qw(number 1)]); }",
    ] {
        assert!(rules::lower(invalid, &mut lib.clone()).is_err());
    }
    rules::lower(program, &mut lib).unwrap();
    let [
        Step::Bytes(1),
        Step::Scan(fields, 0),
        Step::Transform(_),
        Step::Context(Projection::Computed(_)),
    ] = lib["decode"].plan.steps.as_slice()
    else {
        panic!("unexpected plan")
    };
    assert_eq!(fields.fields[&'Y'].ty, Ty::Bool);
    assert_eq!(fields.fields[&'Y'].end(2, 1), Some(5));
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
            Evaluation::Inputs { .. } if b.plan.inputs.instance.is_some() => {
                "+{}, 'Example'".into()
            }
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
        "BEGIN { add_rule('wrong roles', [qw(builtin edit)], [qw(array 1)], [qw(number 2 start 0)], [qw(number 3 size end)], [qw(rest 4 added)], [qw(compute out Kataron::Operations::range source source size)], [qw(store out)], [qw(yield out)], [qw(context Kataron::Operations::final_item)]); }",
        "BEGIN { add_rule('unknown resource', [qw(builtin edit)], [qw(inputs list)], [qw(output 1 replace Missing)]); }",
        "BEGIN { add_rule('missing type', [qw(builtin options)], [qw(write_pairs = - Int i)]); }",
        "BEGIN { add_rule('duplicate suffix', [qw(builtin options)], [qw(write_pairs = - Int i Int i Num)]); }",
    ] {
        assert!(rules::lower(bad, &mut lib.clone()).is_err(), "{bad}");
    }
    rules::lower("BEGIN { add_rule('valid', [qw(builtin edit)], [qw(array 1)], [qw(number 2 start 0)], [qw(number 3 size end)], [qw(rest 4 added)], [qw(compute out Kataron::Operations::range source start size)], [qw(store added)], [qw(yield out)], [qw(context Kataron::Operations::final_item)]); }",&mut lib).unwrap();
}

#[test]
fn layout_uses_declared_delimiters_and_advance_function() {
    let mut lib = Library::new();
    load(
        "package Local; sub decode[Pure]($fmt: Str, $data: Str): Any;",
        &mut lib,
    )
    .unwrap();
    rules::lower("BEGIN {
        add_fact('grammar',[qw(layout custom ! {})]);
        add_fact('letter',[qw(field custom Y Bool each 3 Kataron::Operations::fixed +)]);
        add_rule('decoder',[qw(builtin decode)],[qw(bytes 2)],[qw(scan custom 1)],[qw(context measured)]);
    }",&mut lib).unwrap();
    let Step::Scan(alphabet, _) = &lib["decode"].plan.steps[1] else {
        panic!("missing scan")
    };
    assert!(matches!(
        layout::parse(alphabet, "{Y}!"),
        Some(layout::Layout::RepeatGroup("Y"))
    ));
    assert!(matches!(
        layout::parse(alphabet, "(Y)*"),
        Some(layout::Layout::Fields(_))
    ));
    let mut input = "Y+!";
    let (field, layout::Count::Remaining) = layout::next(alphabet, &mut input).unwrap() else {
        panic!("unrecognized modifier")
    };
    assert_eq!(field.end(4, 1), Some(7));
    assert_eq!(input, "");
}

#[test]
fn pure_sequence_operators_keep_return_and_write_separate() {
    use crate::typeops::Value::{Int as Index, Seq};
    use Ty::*;
    let ops = &crate::prelude::OPERATORS;
    let original = Tuple(vec![Int, Str, Bool]);
    for (offset, count, selected, retained) in [
        (0, 0, vec![], vec![Num, Int, Str, Bool]),
        (-2, 1, vec![Str], vec![Int, Num, Bool]),
        (0, -1, vec![Int, Str], vec![Num, Bool]),
        (1, -4, vec![], vec![Int, Num, Str, Bool]),
        (3, -1, vec![], vec![Int, Str, Bool, Num]),
        (1, isize::MAX, vec![Str, Bool], vec![Int, Num]),
        (9, 1, vec![], vec![Int, Str, Bool, Num]),
    ] {
        let mut inputs = vec![
            Seq(original.clone()),
            Index(Some(offset)),
            Index(Some(count)),
        ];
        assert_eq!(
            ops["Kataron::Operations::range"]
                .run(inputs.clone())
                .unwrap()
                .ty()
                .unwrap(),
            Tuple(selected)
        );
        inputs.push(Seq(Tuple(vec![Num])));
        assert_eq!(
            ops["Kataron::Operations::replace"]
                .run(inputs)
                .unwrap()
                .ty()
                .unwrap(),
            Tuple(retained)
        );
    }
}
