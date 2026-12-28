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
        "package Sample; def invalid: Rule = rule(['format', 'bad', 'Kataron::Perl::Layout::single_count', 'Kataron::Meta::Seq::range']);",
        "package Sample; def invalid: Rule = rule(['builtin', 'output'], ['edit','implicit','@_','@ARGV','advance','Kataron::Perl::Sequence::remove_first', 'Kataron::Meta::Seq::final_item']);",
        "package Sample; def missing: Rule = rule(['builtin', 'absent'], ['list']); ",
        "package Sample; def bad_slot: Rule = rule(['builtin', 'output'], ['text_at', '2']); ",
        "package Sample; def unknown: Rule = rule(['builtin', 'output'], ['typo']); ",
        "package Sample; def computed: Rule = rule(['text_list', 'output),', 'dynamic(']); ",
        "package Sample; def a: Rule = rule(['builtin', 'output'], ['text_list']); def b: Rule = rule(['builtin', 'output'], ['edit_text']); ",
        "package Sample; def wrong_order: Rule = rule(['builtin', 'output'], ['context', 'measured'], ['list']); ",
        "package Sample; def impure_guard: Rule = rule(['builtin', 'output'], ['declared_when', 'Kataron::Perl::Scalar::reads_clock', 'integer:1']);",
        "package Sample; def wrong_kind: Rule = rule(['builtin', 'output'], ['declared_when', 'Kataron::Perl::Scalar::reads_clock', 'inside']);",
        "package Sample; def bad_guard: Rule = rule(['builtin', 'output'], ['effect_when', 'IO', 'none', 'Kataron::Perl::Scalar::reads_clock', 'arity:']);",
        "package Sample; def bad_escape: Rule = rule(['builtin', 'output'], ['effect_when', 'State', 'escape:1', 'Kataron::Perl::Scalar::reads_clock', 'arity']);",
        "package Sample; def no_input: Rule = rule(['builtin', 'output'], ['store']); ",
        "package Sample; def unfinished: Rule = rule(['builtin', 'output'], ['list']); ",
        "package Sample; def no_evidence: Rule = rule(['builtin', 'output'], ['on_hit', 'result', 'Kataron::Meta::Type::defined_type', 'result']); ",
        "package Sample; def block: Rule = rule(['format', 'one', 'Kataron::Perl::Layout::single_count', 'Kataron::Perl::Layout::counted']); def overlap: Rule = rule(['field', 'layout', 'xx', 'Str', 'one', '2']); ",
        "package Sample; def units: Rule = rule(['format', 'each', 'Kataron::Perl::Layout::repeat_count', 'Kataron::Perl::Layout::fixed']); def zero: Rule = rule(['field', 'layout', 'x', 'Str', 'each', '0']); ",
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
    let program = "package Sample;
        def decode: Rule = rule(['builtin', 'decode'], ['scan', 'custom', '1', '2'], ['transform', 'Kataron::Meta::Seq::reverse_seq'], ['context', 'Kataron::Meta::Seq::final_item']);
        def units: Rule = rule(['format', 'each', 'Kataron::Perl::Layout::repeat_count', 'Kataron::Perl::Layout::fixed']);
        def custom: Rule = rule(['field', 'custom', 'Y', 'Bool', 'each', '3']);
    ";
    for invalid in [
        "package Sample; def a: Rule = rule(['builtin', 'decode'], ['scan', 'custom', '1', '2'], ['context', 'Kataron::Meta::Seq::final_item']); ",
        "package Sample; def a: Rule = rule(['builtin', 'decode'], ['array', '1'], ['number', '1']); ",
    ] {
        assert!(rules::lower(invalid, &mut lib.clone()).is_err());
    }
    rules::lower(program, &mut lib).unwrap();
    let [
        Step::Scan(fields, 0, 1),
        Step::Transform(_),
        Step::Context(Projection::Computed(_)),
    ] = lib["decode"].plan.steps.as_slice()
    else {
        panic!("unexpected plan")
    };
    assert_eq!(fields.fields[&'Y'].ty, Ty::Bool);
    assert_eq!(fields.fields[&'Y'].advance(2, Some(1)), Some((Some(5), 5)));
}

// Exercise name resolution, not runtime behavior. Never execute the generated
// source (it contains process, filesystem, network and IPC operations).
#[test]
fn all_declared_calls_resolve_with_and_without_core_qualification() {
    let mut source = String::from("use v5.40;\n");
    let mut pairs = vec![];
    for (key, b) in LIB
        .as_ref()
        .unwrap()
        .calls
        .iter()
        .filter(|(k, _)| !k.contains("::"))
    {
        let name = key.as_str();
        if let Some(letter) = name.strip_prefix('-') {
            source.push_str(&format!("sub file_{letter} {{ {name} 'path' }}\n"));
            continue;
        }
        let args = match b.plan.eval {
            Evaluation::Inputs { .. } if b.plan.inputs.instance.is_some() => {
                "+{}, 'Example'".into()
            }
            Evaluation::Location(_) => "$target".into(),
            _ if b.plan.steps.iter().any(|s| matches!(s, Step::Scan(..))) => "'C', 'x'".into(),
            Evaluation::Edit(_) if b.min != 0 => "@items".into(),
            Evaluation::Delete(_) => "$hash{key}".into(),
            Evaluation::Container => "%hash".into(),
            _ => vec!["1"; b.min].join(", "),
        };
        let setup = match b.plan.eval {
            Evaluation::Location(_) => "my $target = 42;",
            Evaluation::Edit(_) if b.min != 0 => "my @items=(1,2);",
            Evaluation::Delete(_) | Evaluation::Container => "my %hash=(key=>1);",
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
    for (name, b) in LIB
        .as_ref()
        .unwrap()
        .calls
        .iter()
        .filter(|(name, _)| name.starts_with('-'))
    {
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
        "package Sample; def wrong_roles: Rule = rule(['builtin', 'edit'], ['edit', 'range', 'Kataron::Meta::Seq::range'], ['context', 'declared']);",
        "package Sample; def unknown_resource: Rule = rule(['builtin', 'edit'], ['inputs', 'list'], ['output', '1', 'replace', 'Missing']); ",
        "package Sample; def missing_type: Rule = rule(['builtin', 'options'], ['write_pairs', '=', '-', 'Int', 'i']); ",
        "package Sample; def duplicate_suffix: Rule = rule(['builtin', 'options'], ['write_pairs', '=', '-', 'Int', 'i', 'Int', 'i', 'Num']); ",
    ] {
        assert!(rules::lower(bad, &mut lib.clone()).is_err(), "{bad}");
    }
    rules::lower("package Sample; def valid: Rule = rule(['builtin', 'edit'], ['edit', 'range', 'Kataron::Perl::Sequence::splice_result'], ['context', 'Kataron::Meta::Seq::final_item']); ",&mut lib).unwrap();
}

#[test]
fn layout_uses_declared_delimiters_and_advance_function() {
    let mut lib = Library::new();
    load(
        "package Local; sub decode[Pure]($fmt: Str, $data: Str): Any;",
        &mut lib,
    )
    .unwrap();
    rules::lower("package Sample;
        def grammar: Rule = rule(['layout', 'custom', '!', '{}']);
        def units: Rule = rule(['format', 'each', 'Kataron::Perl::Layout::repeat_count', 'Kataron::Perl::Layout::fixed']);
        def custom_policy: Rule = rule(['format', 'pads', 'Kataron::Perl::Layout::repeat_count', 'Kataron::Perl::Layout::counted']);
        def padded: Rule = rule(['field', 'custom', 'P', 'Str', 'pads', '2']);
        def letter: Rule = rule(['field', 'custom', 'Y', 'Bool', 'each', '3', '+']);
        def decoder: Rule = rule(['builtin', 'decode'],['scan', 'custom', '1', '2'],['context', 'measured']);
    ",&mut lib).unwrap();
    let Step::Scan(alphabet, _, _) = &lib["decode"].plan.steps[0] else {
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
    assert_eq!(field.advance(4, Some(1)), Some((Some(7), 7)));
    assert_eq!(input, "");
    let project = |fmt| layout::fields(alphabet, fmt, Some(0), 0);
    assert_eq!(project("Y2"), Some((Ty::Undef, Ty::Tuple(vec![]))));
    assert_eq!(project("P2"), Some((Ty::Str, Ty::Tuple(vec![Ty::Str; 2]))));
    let padded = &alphabet.fields[&'P'];
    assert_eq!(padded.advance(4, None), Some((None, 0)));
    assert_eq!(padded.advance(4, Some(0)), Some((Some(4), 0)));
    assert_eq!(padded.advance(4, Some(3)), Some((Some(6), 0)));
    assert_eq!(project("P257"), None);
    assert_eq!(project("P9999999999999999999999999"), None);
}

#[test]
fn pure_sequence_operators_keep_return_and_write_separate() {
    use crate::types::reduction::Value::{Int as Index, Seq};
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
            ops["Kataron::Meta::Seq::range"]
                .run(inputs.clone())
                .unwrap()
                .ty()
                .unwrap(),
            Tuple(selected)
        );
        inputs.push(Seq(Tuple(vec![Num])));
        assert_eq!(
            ops["Kataron::Meta::Seq::replace"]
                .run(inputs)
                .unwrap()
                .ty()
                .unwrap(),
            Tuple(retained)
        );
    }
}

#[test]
fn omitted_and_unresolved_counts_have_distinct_evidence() {
    use Ty::*;
    let Evaluation::Edit(edit) = LIB.as_ref().unwrap().calls["splice"].plan.eval else {
        panic!("expected array edit")
    };
    let run = |args| {
        let update = edit
            .apply(Tuple(vec![Int, Str]), 0, Some((Tuple(vec![]), args)))
            .unwrap();
        (update.after, update.result)
    };
    assert_eq!(run(vec![Some(1)]), (Tuple(vec![Int]), Tuple(vec![Str])));
    let (stored, removed) = run(vec![Some(1), None]);
    assert_eq!(removed, Str.array());
    assert_eq!(stored, Int.join(Str).array());
}

#[test]
fn success_projections_require_the_declared_observations_and_positions() {
    let mut lib = Library::new();
    load("package Sample; sub next<K: Type, V: Type>[State]($c: Any): Context<Any, Tuple<K, V>>; sub other[Pure]($c: Any): Context<Any, Tuple<Any, Any>>;", &mut lib).unwrap();
    for bad in [
        "package Sample; def no_keys: Rule = rule(['builtin', 'other'], ['on_success', 'Kataron::Perl::Sequence::entry', 'key', 'value']);",
        "package Sample; def wrong_kind: Rule = rule(['builtin', 'other'], ['on_success', 'Kataron::Meta::Seq::final_item', 'list']);",
        "package Sample; def off_end: Rule = rule(['builtin', 'next'], ['container'], ['bind', 'K', 'key'], ['bind', 'V', 'value'], ['on_success', 'Kataron::Perl::Sequence::entry', 'key', 'value'], ['key_at', '3']);",
    ] {
        assert!(rules::lower(bad, &mut lib.clone()).is_err(), "{bad}");
    }
    rules::lower("package Sample; def ok: Rule = rule(['builtin', 'next'], ['container'], ['bind', 'K', 'key'], ['bind', 'V', 'value'], ['on_success', 'Kataron::Perl::Sequence::entry', 'value', 'key'], ['key_at', '2']);", &mut lib).unwrap();
    assert_eq!(lib["next"].plan.key_at, Some(1));
}

#[test]
fn binary_and_event_policy_is_closed_and_typed() {
    use Ty::*;
    use policy::{Event, binary};
    let source = kataron_models::STANDARD_RULES;
    for bad in [
        source.replace("'defined_subtype:2:Int'", "'defined_subtype:3:Int'"),
        source.replace("'defined_subtype:2:Int'", "'type:2'"),
        source.replace("'identity', '=='", "'identity', '+'"),
        source.replace("'raise', 'Exn'", "'write', 'Exn'"),
        source.replace("'fact', 'text_length'", "'fact', 'defined'"),
        source.replace("'require', 'IO', 'Exn'", "'require'"),
    ] {
        assert!(rules::validate(&bad, &mut "").is_err());
    }
    assert_eq!(binary("//", Unknown, Str, &[]), Unknown);
    assert_eq!(binary("//", Int.nullable(), Str, &[]), Int.join(Str));
    assert_eq!(binary("<=>", Num, Int, &[]), Int.nullable());
    assert_eq!(binary("&", Str, Int, &[]), Unknown);
    assert_eq!(binary("+", Int.nullable(), Int, &[]), Int);
    assert_eq!(
        Event::Require.effects().labels,
        ["IO".to_owned(), "Exn".to_owned()].into()
    );
}

#[test]
fn edits_compute_the_value_sequence_and_bound_together() {
    use Ty::*;
    let edit = |name: &str| {
        let Evaluation::Edit(edit) = lookup(name).unwrap().plan.eval else {
            panic!("expected edit")
        };
        edit
    };
    for name in ["pop", "shift"] {
        let f = edit(name);
        let known = f.apply(Str.array(), 2, None).unwrap();
        assert_eq!(
            (known.result, known.after, known.minimum),
            (Str, Str.array(), 1)
        );
        let maybe = f.apply(Str.array(), 0, None).unwrap();
        assert_eq!(maybe.result, Str.nullable());
        let empty = f.apply(Tuple(vec![]), 0, None).unwrap();
        assert_eq!((empty.result, empty.minimum), (Undef, 0));
        assert!(
            f.apply(Str.array(), 0, Some((Tuple(vec![]), vec![])))
                .is_err()
        );
    }
    for (name, expected) in [("push", vec![Int, Str]), ("unshift", vec![Str, Int])] {
        let result = edit(name)
            .apply(Tuple(vec![Int]), 1, Some((Tuple(vec![Str]), vec![])))
            .unwrap();
        assert_eq!(
            (result.after, result.result, result.minimum),
            (Tuple(expected), Int, 1)
        );
    }
    let result = edit("splice")
        .apply(Tuple(vec![Str]), 1, Some((Tuple(vec![Int]), vec![Some(0)])))
        .unwrap();
    assert_eq!(
        (result.after, result.result, result.minimum),
        (Tuple(vec![Int]), Tuple(vec![Str]), 1)
    );
}
