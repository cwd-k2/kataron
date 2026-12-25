//! Select the algorithm once for the dispatch root. An ancestor's
//! preferred MRO does not change the algorithm halfway through the walk.
use super::Edges;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Algorithm {
    Dfs,
    C3,
    Unknown,
}

pub(super) fn dfs(root: &str, edges: &Edges) -> Option<Vec<String>> {
    // Distinguish a repeated diamond ancestor from an active cycle.
    let mut seen = BTreeSet::new();
    let mut active = BTreeSet::new();
    let mut order = Vec::new();
    let mut stack = vec![(root, false)];
    while let Some((class, exit)) = stack.pop() {
        if exit {
            active.remove(class);
            continue;
        }
        if active.contains(class) {
            return None;
        }
        if !seen.insert(class) {
            continue;
        }
        if active.len() >= 128 {
            return None;
        }
        active.insert(class);
        order.push(class.to_owned());
        stack.push((class, true));
        if let Some(parents) = edges.get(class) {
            stack.extend(parents.as_ref()?.iter().rev().map(|s| (s.as_str(), false)));
        }
    }
    Some(order)
}

// C3 picks a head only if no other sequence still requires it later.
// Cycles and inconsistent precedence yield no inherited candidates.
pub(super) fn c3(
    name: &str,
    edges: &Edges,
    visiting: &mut BTreeSet<String>,
    cache: &mut BTreeMap<String, Vec<String>>,
) -> Option<Vec<String>> {
    if let Some(order) = cache.get(name) {
        return Some(order.clone());
    }
    if visiting.len() >= 128 || !visiting.insert(name.to_owned()) {
        return None;
    }
    let mut result = vec![name.to_owned()];
    if let Some(bases) = edges.get(name) {
        let bases = bases.as_ref()?;
        let mut seqs = vec![];
        for base in bases {
            seqs.push(c3(base, edges, visiting, cache)?);
        }
        seqs.push(bases.clone());
        while seqs.iter().any(|v| !v.is_empty()) {
            let next = seqs
                .iter()
                .filter_map(|v| v.first())
                .find(|head| !seqs.iter().any(|v| v.iter().skip(1).any(|s| s == *head)))?
                .clone();
            for v in &mut seqs {
                if v.first() == Some(&next) {
                    v.remove(0);
                }
            }
            result.push(next);
        }
    }
    visiting.remove(name);
    cache.insert(name.to_owned(), result.clone());
    Some(result)
}
