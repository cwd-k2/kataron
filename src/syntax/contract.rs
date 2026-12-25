//! Extract only annotation ranges. The Perl parser confirms every anchor
//! before we accept it, so quoted text, POD and heredocs cannot declare facts.
use crate::Span;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default, Debug)]
pub(crate) struct Header {
    pub binders: Vec<String>,
    pub effects: Option<String>,
    pub result: Option<String>,
    pub premises: Vec<String>,
    pub args: Vec<Option<String>>,
}
#[derive(Clone, Default)]
pub(crate) struct Contracts {
    pub subs: BTreeMap<usize, Header>,
    pub variables: BTreeMap<usize, String>,
    pub terms: BTreeMap<usize, (Span, String, Header)>,
    pub regions: Vec<Span>,
    pub validations: BTreeMap<usize, String>,
    pub erasures: Vec<Span>,
}
#[derive(Clone)]
struct Edit {
    anchor: usize,
    kind: &'static str,
    erase: Vec<Span>,
    vars: Vec<(usize, String)>,
    header: Header,
    end: usize,
}
impl Edit {
    fn new(anchor: usize, kind: &'static str) -> Self {
        Self {
            anchor,
            kind,
            erase: vec![],
            vars: vec![],
            header: Header::default(),
            end: anchor,
        }
    }
}
// Mirrors syntax/scan.h. A successful probe contains only spans into the
// supplied suffix. Names and type judgments stay in the Rust frontend.
#[repr(C)]
#[derive(Clone, Default)]
struct Part {
    kind: usize,
    start: usize,
    end: usize,
    key: usize,
}
unsafe extern "C" {
    fn kt_variant(src: *const u8, size: usize, next: *mut usize, out: *mut Part) -> i32;
    fn kt_scan(
        word: *const u8,
        len: usize,
        src: *const u8,
        size: usize,
        out: *mut Part,
        capacity: usize,
        end: *mut usize,
    ) -> i32;
}
pub(crate) fn variants(rhs: &str, offset: usize) -> Result<Vec<(Span, &str)>, String> {
    let mut pos = 0;
    let mut result = Vec::new();
    loop {
        let mut p = Part::default();
        // SAFETY: the input slice is borrowed for this call only. Each
        // output is a separate writable local of the declared C layout.
        if unsafe { kt_variant(rhs.as_ptr(), rhs.len(), &mut pos, &mut p) } == 0 {
            return Err("invalid constructor list".into());
        }
        result.push((offset + p.start..offset + p.end, &rhs[p.start..p.end]));
        if pos == rhs.len() {
            return Ok(result);
        }
    }
}
fn probe(src: &str, at: usize, word: &str, parts: &mut Vec<Part>) -> Option<Edit> {
    let base = at + word.len();
    let tail = &src[base..];
    let mut end = 0;
    let count = loop {
        // SAFETY: the two slices outlive the call, lengths are byte counts,
        // and the writable array and end offset are exclusive. Nothing escapes.
        let n = unsafe {
            kt_scan(
                word.as_ptr(),
                word.len(),
                tail.as_ptr(),
                tail.len(),
                parts.as_mut_ptr(),
                parts.len(),
                &mut end,
            )
        };
        match n {
            -2 => parts.resize(parts.len() * 2, Part::default()),
            ..=0 => return None,
            n => break n as usize,
        }
    };
    let kind = match word {
        "sub" => "sub",
        "my" => "my",
        "where" => "where",
        "resolve" | "validate" => "validate",
        _ => "term",
    };
    let mut e = Edit::new(at, kind);
    e.end = base + end;
    for part in &parts[..count] {
        let range = base + part.start..base + part.end;
        let raw = &src[range.clone()];
        match part.kind as u8 {
            b'_' => {
                e.header.args.push(None);
                continue;
            }
            b'v' | b':' => {
                let value = clean(raw[1..].trim());
                let key = if part.key == usize::MAX {
                    at
                } else {
                    base + part.key
                };
                e.vars.push((key, value.clone()));
                if part.kind == b':' as usize {
                    e.header.args.push(Some(value))
                }
            }
            b'<' | b'[' | b'(' => {
                let v = clean(raw[1..raw.len() - 1].trim());
                if kind == "validate" {
                    e.header.result = Some(v)
                } else if raw.starts_with('<') {
                    e.header.binders.push(v)
                } else if raw.starts_with('[') {
                    e.header.effects = Some(v)
                } else {
                    e.header.premises.push(v)
                }
                if kind == "where" {
                    continue;
                }
            }
            b'r' => {
                let result = raw.strip_prefix(':');
                let tail = clean(result.unwrap_or(raw).trim());
                let (ret, premise) = tail
                    .match_indices("where")
                    .find(|(i, _)| {
                        (*i == 0 || tail[..*i].ends_with(char::is_whitespace))
                            && tail[*i + 5..].starts_with(char::is_whitespace)
                    })
                    .map_or((tail.as_str(), None), |(i, _)| {
                        (&tail[..i], Some(&tail[i + 5..]))
                    });
                if result.is_some() {
                    e.header.result = Some(ret.trim().into())
                }
                if let Some(p) = premise {
                    e.header.premises.push(p.trim().into())
                }
            }
            b'd' | b'w' => {
                e.end = range.end;
                e.erase.push(at..e.end);
                continue;
            }
            b'}' => {
                e.erase.push(range.start..range.start + 1);
                continue;
            }
            _ => unreachable!(),
        }
        e.erase.push(range);
    }
    Some(e)
}
fn clean(s: &str) -> String {
    let mut bytes = s.as_bytes().to_vec();
    let mut quote = None;
    let mut comment = false;
    let mut escaped = false;
    for b in &mut bytes {
        if comment {
            if *b == b'\n' {
                comment = false
            } else {
                *b = b' '
            }
        } else if let Some(q) = quote {
            if escaped {
                escaped = false
            } else if *b == b'\\' {
                escaped = true
            } else if *b == q {
                quote = None
            }
        } else if *b == b'#' {
            comment = true;
            *b = b' '
        } else if matches!(*b, b'\'' | b'"') {
            quote = Some(*b)
        }
    }
    String::from_utf8(bytes).unwrap()
}
fn mask(src: &str, edits: &[Edit]) -> String {
    let mut buf = src.as_bytes().to_vec();
    for edit in edits {
        for r in &edit.erase {
            for b in &mut buf[r.clone()] {
                if *b != b'\n' {
                    *b = b' '
                }
            }
        }
        if edit.kind == "term" {
            buf[edit.anchor] = b'0'
        }
        if edit.kind == "where" {
            buf[edit.anchor] = b'0';
            buf[edit.anchor + 1] = b';'
        }
    }
    String::from_utf8(buf).expect("whole characters masked")
}
pub(super) fn lower(src: &str) -> Option<(String, Contracts)> {
    if !src.contains([':', '<', '[']) && !src.contains("data ") && !src.contains("impl ") {
        return None;
    }
    let mut edits = vec![];
    let mut pos = 0;
    let mut parts = vec![Part::default(); 16];
    while let Some(i) = src[pos..].find(|c: char| c.is_ascii_alphabetic()) {
        let at = pos + i;
        pos = at
            + src[at..]
                .bytes()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
                .count();
        let word = &src[at..pos];
        if at > 0
            && (src.as_bytes()[at - 1].is_ascii_alphanumeric()
                || b"$@%&_:".contains(&src.as_bytes()[at - 1]))
        {
            continue;
        }
        match word {
            "validate" | "resolve" | "sub" | "my" => {}
            "def" | "impl" | "data" | "where"
                if src[..at]
                    .trim_end_matches([' ', '\t', '\r'])
                    .ends_with([';', '{', '}', '\n'])
                    || src[..at].trim().is_empty() => {}
            _ => continue,
        }
        if let Some(edit) = probe(src, at, word, &mut parts) {
            pos = edit.end;
            edits.push(edit);
        }
    }
    if edits.is_empty() {
        return None;
    }
    // Discover anchors on the same Perl surface used for final checking.
    // Otherwise an ambiguous regex can hide later type annotations.
    let candidate = mask(src, &edits);
    let tree = super::parser().parse(&candidate, None)?;
    let tree = super::recover::retry(&candidate, &tree).unwrap_or(tree);
    let mut valid = BTreeSet::new();
    let mut todo = vec![tree.root_node()];
    while let Some(n) = todo.pop() {
        let kind = match n.kind() {
            "function_call_expression" => "validate",
            "variable_declaration" => "my",
            "subroutine_declaration_statement" | "anonymous_subroutine_expression" => "sub",
            "expression_statement" => "term",
            _ => "",
        };
        if !kind.is_empty() {
            valid.insert((n.start_byte(), kind));
        }
        todo.extend(n.named_children(&mut n.walk()).filter(|c| !c.is_extra()));
    }
    edits.retain(|e| valid.contains(&(e.anchor, if e.kind == "where" { "term" } else { e.kind })));
    if edits.is_empty() {
        return None;
    }
    let text = mask(src, &edits);
    let mut table = Contracts::default();
    let mut scopes: Vec<(usize, Header)> = vec![];
    for e in edits {
        table.erasures.extend(e.erase.iter().cloned());
        scopes.retain(|(end, _)| *end > e.anchor);
        if e.kind == "where" {
            scopes.push((e.erase[1].start, e.header));
            continue;
        }
        let mut h = e.header;
        for (_, outer) in scopes.iter().rev() {
            h.binders.splice(0..0, outer.binders.clone());
            h.premises.splice(0..0, outer.premises.clone());
        }
        match e.kind {
            "validate" => {
                table.validations.insert(e.anchor, h.result.unwrap());
            }
            "term" => {
                let range = e.anchor..e.end;
                table
                    .terms
                    .insert(e.anchor, (range.clone(), clean(&src[range]), h));
            }
            "sub" => {
                table.subs.insert(e.anchor, h);
            }
            _ => {}
        }
        table.variables.extend(e.vars);
        table.regions.extend(e.erase);
    }
    Some((text, table))
}
