//! Source-preserving operations for annotated ranges. The formatter never
//! rewrites Perl expressions, string literals, POD or comments.
use super::*;
use crate::{Location, Symbol, types::Ty};

impl Document {
    pub fn package_at(&self, at: usize) -> &str {
        let entries = self.packages.get_or_init(|| {
            self.root()
                .children()
                .into_iter()
                .filter(|n| n.kind() == "package_statement")
                .map(|n| (n.span().start, n.get("name").to_owned()))
                .collect()
        });
        let end = entries.partition_point(|(pos, _)| *pos <= at);
        entries[..end].last().map_or("main", |(_, p)| p)
    }
    // Semantic token indices follow the LSP legend in the server.
    pub fn contract_tokens(&self) -> Vec<(Span, u32)> {
        let mut tokens = vec![];
        let Some(c) = self.root().contracts() else {
            return tokens;
        };
        for region in c.regions.iter().chain(
            c.erasures
                .iter()
                .filter(|r| self.text[r.start..].starts_with("where")),
        ) {
            let mut i = region.start;
            let buf = self.text.as_bytes();
            while i < region.end {
                let b = buf[i];
                let start = i;
                i += 1;
                match b {
                    b'\'' | b'"' => {
                        while i < region.end {
                            let ch = buf[i];
                            i += 1;
                            if ch == b {
                                break;
                            }
                            if ch == b'\\' {
                                i += 1
                            }
                        }
                    }
                    b'#' => {
                        while i < region.end && buf[i] != b'\n' {
                            i += 1
                        }
                    }
                    b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                        while i < region.end {
                            if buf[i].is_ascii_alphanumeric() || buf[i] == b'_' {
                                i += 1
                            } else if buf[i..].starts_with(b"::") {
                                i += 2
                            } else {
                                break;
                            }
                        }
                        if start > 0 && b"$@%".contains(&buf[start - 1]) {
                            continue;
                        }
                        let name = &self.text[start..i];
                        let kind = match name {
                            "def" | "data" | "where" | "impl" | "axiom" | "auto_prove" => 0,
                            "Type" | "Prop" | "Row" | "Kind" | "Effect" => 1,
                            _ if name.starts_with(char::is_uppercase) => 1,
                            _ => continue,
                        };
                        tokens.push((start..i, kind))
                    }
                    _ => {}
                }
            }
        }
        tokens.sort_by_key(|(r, _)| r.start);
        tokens.dedup();
        tokens
    }
    pub(crate) fn register_scopes(&self, path: &str, out: &mut Report) {
        let root = self.root();
        let mut todo = vec![(root, 0..self.text.len())];
        let mut regions = vec![];
        while let Some((n, mut scope)) = todo.pop() {
            if matches!(
                n.kind(),
                "block" | "subroutine_declaration_statement" | "anonymous_subroutine_expression"
            ) {
                scope = n.span();
            }
            if let Some(h) = n.header() {
                regions.push((scope.clone(), h.binders.clone()))
            }
            if matches!(n.kind(), "scalar" | "array" | "hash") {
                let span = n.span();
                out.scopes.insert(span.start, span.start..scope.end);
            }
            todo.extend(n.children().into_iter().map(|child| (child, scope.clone())));
        }
        let Some(c) = root.contracts() else { return };
        for (span, text, _) in c.terms.values() {
            if let Some((head, _)) = text.split_once('=') {
                if let Some((_, list)) = head.split_once('<') {
                    if let Some((list, _)) = list.rsplit_once('>') {
                        regions.push((span.clone(), vec![list.into()]))
                    }
                }
            }
        }
        for (scope, groups) in regions {
            let mut start = scope.start;
            for group in groups {
                for item in crate::signature::parts(&group, ",") {
                    let Some((name, _)) = item.split_once(':') else {
                        continue;
                    };
                    let name = name.trim();
                    if name.is_empty() {
                        continue;
                    }
                    let Some(index) =
                        self.text[start..scope.end]
                            .match_indices(name)
                            .find_map(|(i, _)| {
                                let at = start + i;
                                (self.text[..at].trim_end().ends_with(['<', ','])
                                    && self.text[at + name.len()..].trim_start().starts_with(':'))
                                .then_some(at)
                            })
                    else {
                        continue;
                    };
                    let span = index..index + name.len();
                    start = span.end;
                    out.scopes.insert(index, scope.clone());
                    out.symbols.push(Symbol {
                        name: name.to_string(),
                        ty: Ty::Var(name.into()),
                        declaration: true,
                        span: span.clone(),
                        def: Location {
                            file: path.into(),
                            span,
                        },
                    });
                }
            }
        }
    }
    pub fn formatted(&self) -> String {
        let mut source = self.text.clone();
        let Some(c) = self.root().contracts() else {
            return source;
        };
        for region in c.regions.iter().rev() {
            let raw = &self.text[region.clone()];
            let prefix = raw.split_once('=').map_or(raw, |(head, _)| {
                if ["def", "impl", "data"].iter().any(|s| raw.starts_with(s)) {
                    head
                } else {
                    raw
                }
            });
            if prefix.contains(['\'', '"', '#', '\n', '\r', '{', '}']) {
                continue;
            }
            let mut s = String::new();
            let mut tail = prefix;
            while let Some(ch) = tail.chars().next() {
                if tail.starts_with("::") {
                    s.push_str("::");
                    tail = &tail[2..];
                    continue;
                }
                if matches!(ch, ':' | ',') {
                    s.truncate(s.trim_end().len());
                    s.push(ch);
                    s.push(' ');
                    tail = tail[1..].trim_start()
                } else {
                    s.push(ch);
                    tail = &tail[ch.len_utf8()..]
                }
            }
            source.replace_range(region.start..region.start + prefix.len(), &s)
        }
        source
    }
}
