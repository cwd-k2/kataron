//! Read the restricted, literal subset shared by trusted library modules.
//! No import, macro expansion or project code runs during collection.
use super::{Expr, parser};
use std::collections::BTreeSet;
pub type Words = Vec<&'static str>;
pub struct Clause {
    pub head: Words,
    pub body: Vec<Words>,
}

fn term(source: &'static str, node: Expr<'_>) -> Result<Words, String> {
    let list = node
        .first()
        .filter(|v| {
            v.kind() == "quoted_word_list"
                && node.kind() == "anonymous_array_expression"
                && node.children().len() == 1
        })
        .ok_or("expected [qw(...)]")?;
    let content = list.first().ok_or("empty term")?;
    let text = &source[content.span()];
    if text.contains('\\') {
        return Err("escaped rule terms are not supported".into());
    }
    Ok(text.split_whitespace().collect())
}

pub fn collect(source: &'static str) -> Result<Vec<Clause>, String> {
    // Use the original Perl grammar even when parsing the syntax policy itself.
    let tree = parser().parse(source, None).ok_or("cannot parse rules")?;
    let root = Expr {
        node: tree.root_node(),
        src: source,
        surface: None,
    };
    let mut clauses = Vec::new();
    let mut errors = vec![];
    root.report_errors(|_, e| errors.push(e.to_owned()));
    if !errors.is_empty() {
        return Err(errors.join(", "));
    }
    let mut seen = BTreeSet::new();
    for stmt in root.children() {
        match stmt.kind() {
            "package_statement" | "use_version_statement" | "use_statement" => continue,
            "expression_statement" if stmt.text() == "1" => continue,
            "phaser_statement" if stmt.text().starts_with("BEGIN") => {}
            _ => return Err(format!("unexpected rule statement {}", stmt.text())),
        }
        for item in stmt.child("block").ok_or("missing BEGIN block")?.children() {
            let call = item
                .first()
                .filter(|v| v.kind() == "function_call_expression")
                .ok_or("expected literal rule")?;
            let args = call.field("arguments").ok_or("missing rule")?.list();
            let [id, head, body @ ..] = args.as_slice() else {
                return Err("missing head".into());
            };
            if id.kind() != "string_literal" || !seen.insert(id.text()) {
                return Err(format!("invalid or duplicate rule {}", id.text()));
            }
            let head = term(source, *head)?;
            let body = body
                .iter()
                .map(|&node| term(source, node))
                .collect::<Result<Vec<_>, _>>()?;
            match (call.get("function"), body.is_empty()) {
                ("add_fact", true) | ("add_rule", false) => (),
                _ => return Err(format!("unexpected clause {}", id.text())),
            }
            clauses.push(Clause { head, body });
        }
    }
    Ok(clauses)
}
