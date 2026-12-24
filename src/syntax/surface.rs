//! Quote only the operands of a declaration for the Perl grammar.
//! Every inserted byte has zero width in the editor's source coordinates.
use super::{Expr, Span, Tree, parser};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
pub(super) struct Surface {
    pub text: String,
    pub contracts: super::contract::Contracts,
    inserted: Vec<usize>,
    starts: BTreeSet<usize>,
    computed: BTreeSet<usize>,
}
struct Candidate {
    start: usize,
    end: usize,
    word: String,
    computed: bool,
    quotes: Vec<usize>,
    comments: Vec<Span>,
    separators: Vec<Span>,
}

fn candidate(src: &str, start: usize) -> Option<Candidate> {
    let s = &src[start..];
    let word = &s[..s.bytes().take(9).position(|b| b == b' ' || b == b'\t')?];
    if !matches!(
        word,
        "type"
            | "newtype"
            | "refine"
            | "data"
            | "prove"
            | "effect"
            | "instance"
            | "fact"
            | "rule"
            | "goal"
    ) {
        return None;
    }
    let body = s[word.len()..].trim_start_matches([' ', '\t']);
    let first = *body.as_bytes().first()?;
    if !(first == b'$'
        || first.is_ascii_uppercase()
        || word == "goal" && first.is_ascii_lowercase()
        || word == "prove" && b"!([{".contains(&first))
    {
        return None;
    }
    let mut at = src.len() - body.len();
    let bytes = src.as_bytes();
    let mut quotes = vec![];
    let mut comments = vec![];
    let mut left = at;
    let mut depth = 0;
    let mut computed = false;
    let mut separators = vec![];
    loop {
        // Like Perl, allow the final semicolon to be implicit at EOF.
        let mut b = bytes.get(at).copied().unwrap_or(b';');
        if b == b'}' && depth == 0 {
            b = b';';
        }
        if b == b'$' {
            computed = true;
        }
        let predicate = word == "refine"
            && at > left
            && bytes[at - 1].is_ascii_whitespace()
            && bytes[at..].starts_with(b"where")
            && bytes.get(at + 5).is_some_and(u8::is_ascii_whitespace);
        let definition = separators.is_empty()
            && matches!(word, "type" | "refine" | "data" | "newtype")
            && b == b'=';
        let variant = word == "data" && depth == 0 && b == b'|';
        if b == b';' || predicate || definition || variant {
            while left < at && bytes[left].is_ascii_whitespace() {
                left += 1;
            }
            let mut right = at;
            while right > left && bytes[right - 1].is_ascii_whitespace() {
                right -= 1;
            }
            quotes.extend([left, right]);
            if b == b';' {
                break;
            }
            if predicate {
                separators.push(at..at + 5);
                break;
            }
            separators.push(at..at + 1);
            left = at + 1;
        } else if b == b'#' {
            let eol = at + src[at..].find('\n')?;
            comments.push(at..eol);
            at = eol;
        } else if b"([{".contains(&b) {
            depth += 1;
        } else if b")]}".contains(&b) {
            depth -= 1;
        } else if !(b.is_ascii_alphanumeric()
            || b.is_ascii_whitespace()
            || b"$_,:?!|.<>-=".contains(&b))
        {
            return None;
        }
        at += 1;
    }
    Some(Candidate {
        start,
        end: at,
        word: word.into(),
        computed,
        quotes,
        comments,
        separators,
    })
}

impl Surface {
    fn lower(src: &str, items: &[Candidate]) -> Self {
        let mut clean = src.as_bytes().to_vec();
        for range in items.iter().flat_map(|i| &i.comments) {
            clean[range.clone()].fill(b' ');
        }
        for sep in items.iter().flat_map(|i| &i.separators) {
            clean[sep.clone()].fill(b' ');
            clean[sep.start] = b',';
        }
        let src = std::str::from_utf8(&clean).unwrap();
        let mut text = String::with_capacity(src.len());
        let mut inserted = vec![];
        let mut starts = BTreeSet::new();
        let mut prev = 0;
        for item in items {
            starts.insert(item.start);
            for &pos in &item.quotes {
                text.push_str(&src[prev..pos]);
                inserted.push(text.len());
                text.push('\'');
                prev = pos;
            }
        }
        text.push_str(&src[prev..]);
        Self {
            text,
            inserted,
            contracts: Default::default(),
            starts,
            computed: items
                .iter()
                .filter(|i| i.computed)
                .map(|i| i.start)
                .collect(),
        }
    }
    pub fn original(&self, i: usize) -> usize {
        i - self.inserted.partition_point(|&p| p < i)
    }
    pub fn computed(&self, start: usize) -> bool {
        self.computed.contains(&start)
    }
    pub fn contains(&self, start: usize) -> bool {
        self.starts.contains(&start)
    }
}

pub(super) fn parse(src: &str) -> Option<(Tree, Surface)> {
    let Some((text, contracts)) = super::contract::lower(src) else {
        return declarations(src);
    };
    let (tree, mut s) = declarations(&text).unwrap_or_else(|| {
        (
            parser().parse(&text, None).unwrap(),
            Surface::lower(&text, &[]),
        )
    });
    s.contracts = contracts;
    Some((tree, s))
}
fn declarations(src: &str) -> Option<(Tree, Surface)> {
    if !src.contains("Kataron") {
        return None;
    }
    let mut items = vec![];
    let mut next = 0;
    for start in
        std::iter::once(0).chain(src.match_indices([';', '{', '}', '\n']).map(|(i, _)| i + 1))
    {
        if start < next {
            continue;
        }
        let start = src.len() - src[start..].trim_start_matches([' ', '\t']).len();
        if let Some(item) = candidate(src, start) {
            next = item.end;
            items.push(item);
        }
    }
    if items.is_empty() {
        return None;
    }
    // First establish statement boundaries without introducing any quote
    // delimiters. Placing quotes inside a multiline Perl string could end
    // that string early and accidentally turn its contents into premises.
    let mut mask = src.as_bytes().to_vec();
    for item in &items {
        for byte in &mut mask[item.start..item.end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
        mask[item.start] = b'0';
        if item.separators.last().is_some_and(|sep| sep.len() == 5) {
            mask[item.end - 1] = b',';
        }
    }
    let masked = std::str::from_utf8(&mask).unwrap();
    let mut parser = parser();
    let outline = parser.parse(masked, None)?;
    let root = Expr {
        node: outline.root_node(),
        src: masked,
        surface: None,
    };
    let mut allowed = BTreeSet::new();
    let mut enabled = BTreeMap::new();
    for stmt in root.statements() {
        if stmt.kind() == "use_statement"
            && !stmt.text().trim_end_matches(';').trim_end().ends_with("()")
        {
            let end = stmt.scope_end();
            let mut enable = |word| {
                let bound = enabled.entry(word).or_insert(0);
                *bound = end.max(*bound);
            };
            match stmt.get("module") {
                "Kataron" => [
                    "type", "refine", "newtype", "data", "prove", "instance", "effect", "fact",
                    "rule", "goal",
                ]
                .into_iter()
                .for_each(&mut enable),
                "Kataron::Library" => ["type", "refine"].into_iter().for_each(&mut enable),
                "Kataron::Rules" => {
                    if let Some(qw) = stmt.child("quoted_word_list") {
                        qw.get("content").split_whitespace().for_each(&mut enable);
                    }
                }
                _ => {}
            }
        }
        if stmt.kind() == "expression_statement" {
            let start = stmt.span().start;
            if let Ok(i) = items.binary_search_by_key(&start, |item| item.start) {
                if enabled
                    .get(items[i].word.as_str())
                    .is_some_and(|&end| start < end)
                {
                    allowed.insert(start);
                }
            }
        }
    }
    items.retain(|a| allowed.contains(&a.start));
    if items.is_empty() {
        return None;
    }
    let surface = Surface::lower(src, &items);
    let tree = parser.parse(&surface.text, None)?;
    Some((tree, surface))
}
