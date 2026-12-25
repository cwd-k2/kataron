//! Semantic queries use byte offsets. Only the client knows wire positions.
use kataron::{
    Document, Report, Span,
    types::{Sig, Ty},
};
use std::collections::BTreeMap;

pub fn signature<'a>(prefix: &str, r: &'a Report) -> Option<(&'a str, &'a Sig, usize)> {
    let (pre, active) = call_site(prefix)?;
    let name = pre
        .trim_end()
        .trim_end_matches("->")
        .trim_end()
        .rsplit(|c: char| !c.is_alphanumeric() && c != '_' && c != ':' && c != '$')
        .next()
        .unwrap_or("");
    // Different calls to one function may select different signatures.
    let current = pre.trim_end().trim_end_matches("->").trim_end().len();
    let symbol = r
        .symbols()
        .iter()
        .find(|s| s.name == name && s.span.end == current)
        .or_else(|| {
            r.symbols()
                .iter()
                .filter(|s| s.declaration)
                .find(|s| s.name == name)
        });
    if let Some(s) = symbol
        && let Ty::Fn(sig) = &s.ty
    {
        return Some((&s.name, sig, active));
    }
    None
}
pub fn hover(r: &Report, at: usize) -> Option<(&Span, String)> {
    let symbol = r.at(at);
    let mut lines = vec![];
    if let Some(s) = symbol {
        lines.push(format!("{}: {}", s.name, s.notation()));
        if let Some(class) = r.dispatch_at(s.span.start) {
            lines.push(format!("dispatch class: {class}"));
        }
        if s.declaration {
            if let Some(path) = r.result_path_at(s.span.start) {
                lines.push(format!("result path: {path}"));
            }
            if let Some(req) = r.requirements_at(s.span.start) {
                lines.push(format!(
                    "requires calls: {}",
                    req.iter().cloned().collect::<Vec<_>>().join(", ")
                ));
            }
            if let Some(uses) = r.guarded_uses_at(s.span.start) {
                lines.push(format!(
                    "guarded uses: {}",
                    uses.iter().cloned().collect::<Vec<_>>().join(", ")
                ));
            }
        }
    }
    // For nested calls use only the innermost obligation at the cursor.
    let proof = r
        .evidence()
        .iter()
        .filter(|e| e.span.contains(&at))
        .min_by_key(|e| e.span.len());
    if let Some(first) = proof {
        for e in r.evidence().iter().filter(|e| e.span == first.span) {
            let reason = e
                .steps
                .last()
                .and_then(|s| s.rule.as_deref())
                .unwrap_or("assumption");
            lines.push(format!("{}  [{}]", e.goal, reason));
        }
    }
    let failure = r.issues().iter().find(|d| d.span.contains(&at));
    if let Some(d) = failure {
        lines.push(format!("{}: {}", d.code, d.message));
        if let Some(source) = r.origin(d) {
            lines.push(format!("{} requires {}", source.name, source.notation()))
        }
    }
    if lines.is_empty() {
        if let Some((site, t)) = r
            .expressions()
            .iter()
            .filter(|(s, t)| s.contains(&at) && *t != Ty::Unknown)
            .min_by_key(|(s, _)| s.len())
        {
            return Some((site, t.notation()));
        }
        return None;
    }
    let span = symbol
        .map(|s| &s.span)
        .or_else(|| proof.map(|e| &e.span))
        .or_else(|| failure.map(|d| &d.span))?;
    Some((span, lines.join("\n")))
}

pub struct Hint {
    pub offset: usize,
    pub ty: String,
    pub explanation: Option<String>,
}
/// Explain the initializer with the exact subexpressions the checker saw.
/// Build the offset index once per request, not once per declaration.
pub fn hints(doc: &Document, r: &Report, visible: Span) -> Vec<Hint> {
    let mut expressions = BTreeMap::new();
    for (span, t) in r.expressions() {
        if span.start >= visible.start && *t != Ty::Unknown {
            expressions
                .entry(span.start)
                .or_insert_with(Vec::new)
                .push((span, t));
        }
    }
    let mut items = vec![];
    for s in r.symbols() {
        if !s.declaration
            || s.span.end < visible.start
            || s.span.end > visible.end
            || matches!(s.ty, Ty::Unknown | Ty::Fn(_))
            || !s.name.starts_with(['$', '@', '%'])
        {
            continue;
        }
        let tail = doc.text[s.span.end..].trim_start();
        if tail.starts_with(':') {
            continue;
        }
        let mut hint = Hint {
            offset: s.span.end,
            ty: s.notation(),
            explanation: None,
        };
        if let Some(rhs) = tail.strip_prefix('=') {
            let start = doc.text.len() - rhs.trim_start().len();
            if let Some(values) = expressions.get(&start) {
                let mut steps = values
                    .iter()
                    .filter(|(span, _)| span.len() <= 120)
                    .take(6)
                    .map(|(span, t)| format!("{}: {}", &doc.text[(*span).clone()], t.notation()))
                    .collect::<Vec<_>>();
                steps.dedup();
                if !steps.is_empty() {
                    hint.explanation = Some(steps.join("\n"));
                }
            }
        }
        items.push(hint);
    }
    items
}
// Keep commas in nested calls, strings and literal containers local to
// their own frame. Works while the user is still typing a closing delimiter.
fn call_site(text: &str) -> Option<(&str, usize)> {
    let mut stack = vec![];
    let mut quote = None;
    let mut escaped = false;
    let mut comment = false;
    for (i, c) in text.char_indices() {
        if comment {
            comment = c != '\n';
            continue;
        }
        if let Some(q) = quote {
            if escaped {
                escaped = false
            } else if c == '\\' {
                escaped = true
            } else if c == q {
                quote = None
            }
            continue;
        }
        match c {
            '#' => comment = true,
            '\'' | '"' => quote = Some(c),
            '(' | '{' | '[' => stack.push((i, c, 0)),
            ')' | '}' | ']' => {
                stack.pop();
            }
            ',' => {
                if let Some((_, _, n)) = stack.last_mut() {
                    *n += 1
                }
            }
            _ => {}
        }
    }
    stack
        .into_iter()
        .rev()
        .find(|(_, c, _)| *c == '(')
        .map(|(i, _, n)| (&text[..i], n))
}
