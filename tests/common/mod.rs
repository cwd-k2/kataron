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
