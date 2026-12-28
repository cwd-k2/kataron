pub const PROGRAMS: &[(&str, &str)] = &[
    ("fold", "42\n12\n2:3:7\n"),
    ("proofs/logic", ""),
    ("generics", "42\n0\n"),
    ("ports", "0\n8080\n"),
    ("types", "3\n"),
    ("result", "user 42\nno user\n"),
    ("magic", "42\n"),
    ("extension/server", "443\n8080\n"),
    ("extension/effects", "42\n"),
    ("extension/constraints", "value: 42\n42\n"),
    ("extension/nested", "42\nok\n"),
    ("extension/settings", "localhost:8080\n8080\n"),
];
pub fn reference() -> Vec<String> {
    let examples = include_str!("../../docs/reference/syntax.md")
        .split("```kataron\n")
        .skip(1)
        .map(|s| s.split("```").next().unwrap())
        .collect::<Vec<_>>();
    examples
        .into_iter()
        .enumerate()
        .map(|(i, part)| {
            let prefix = match i {
                8..=10 => {
                    concat!(
                        include_str!("../fixtures/packages/option.pl"),
                        include_str!("../fixtures/packages/result.pl"),
                        "\n"
                    )
                }
                13 => "def IsPositive($n: Int): Prop = $n > 0;\n",
                _ => "",
            };
            format!("{prefix}{part}")
        })
        .collect()
}

// These lessons use the compiler, including for imports without a runtime .pm.
pub const LESSONS: &[(&str, &str)] = &[
    ("static/functions", "42\nno note\n"),
    ("static/groups", "42:ready\n"),
    ("static/products", "18 / 1h35\n"),
    ("static/records", "7 seven\nnone\n"),
    ("static/sequences", "Lin done\n"),
    ("static/effects", "saved\n"),
    ("static/scope", "blue 21\n"),
    ("language/callbacks", "info: ready\n"),
    ("language/dictionary", "n=42\n"),
    ("language/kinds", "42\n"),
    ("language/premises", "42\n"),
    ("language/receivers", "Demo::Admin\nDemo::User\n42\n"),
    ("language/refinements", "35\n100\n"),
    ("language/tuples", "42 job-42\n"),
    ("language/values", "blue 42\n"),
    ("modules/client", "42 ship\n"),
    ("modules/context", "MUG 84\n"),
    ("modules/policy", "21,42\n"),
    ("modules/readonly", "42\nmissing\n"),
    ("modules/lookup", "2\n42\nLin\n"),
    ("inference/binary", "A 42\n01011000 89\n"),
    ("inference/calls", "1200 ask\n42\nblue\n"),
    ("inference/context", "2 blue red\nold 1 2 3\nempty\n"),
    ("inference/exceptions", "42\nskipped\n"),
    ("inference/guards", "pending\n16\ndirectory\n42\nsame\n"),
    ("inference/shared", "1\nretry\n"),
    ("runtime/fields", "42\n"),
    ("runtime/validation", "bad\nok\n"),
    ("runtime/writes", "42\n"),
    ("editor/price", "42\n"),
];

pub fn lesson_root(name: &str) -> Option<&'static str> {
    name.starts_with("modules/").then_some("example/modules")
}
