use kataron::{Report, Workspace};

fn report(s: &str) -> Report {
    let mut ws = Workspace::default();
    ws.insert("app.pl", s.into());
    ws.analyze().remove("app.pl").unwrap()
}

fn codes(s: &str) -> Vec<&'static str> {
    report(s).issues().iter().map(|d| d.code).collect()
}

fn inferred(r: &Report, key: &str) -> String {
    r.symbols()
        .iter()
        .rfind(|s| s.declaration && s.name == key)
        .unwrap()
        .notation()
}

fn example(i: usize) -> &'static str {
    include_str!("../../../docs/reference/syntax.md")
        .split("```kataron\n")
        .nth(i + 1)
        .unwrap()
        .split("```")
        .next()
        .unwrap()
}

mod context;
mod declarations;
mod effects;
mod guards;
mod programs;
