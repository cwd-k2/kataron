//! Resolve by structural type, independent of declaration order and aliases.
//! Every variable must be determined by the head. Multiple matches fail.
use crate::types::{Bindings, Definition, Judgment, Names, Static, Ty};
fn candidates(names: &Names) -> impl Iterator<Item = (&str, &Definition, &Ty)> {
    names
        .range("#impl:".to_owned()..)
        .take_while(|(k, _)| k.starts_with("#impl:"))
        .filter_map(|(k, d)| {
            let Ty::Static(s) = &d.body else { return None };
            let Static::Value(t) = s.as_ref() else {
                return None;
            };
            Some((k.as_str(), d, t))
        })
}
fn binds(pattern: &Ty, target: &Ty, params: &[String]) -> Option<Bindings> {
    let mut b = Bindings::new();
    pattern.bind(target, &mut b);
    (params.iter().all(|p| b.contains_key(p)) && pattern.subst(&b) == *target).then_some(b)
}
pub(super) fn overlap(names: &Names, target: &Ty, params: &[String]) -> bool {
    candidates(names).any(|(_, d, head)| {
        binds(head, target, &d.params).is_some() || binds(target, head, params).is_some()
    })
}
pub(crate) fn resolve<'a>(
    names: &'a Names,
    target: &Ty,
) -> Result<(&'a str, Vec<Judgment>), String> {
    let mut found = None;
    for (key, d, head) in candidates(names) {
        if let Some(b) = binds(head, target, &d.params) {
            if found.is_some() {
                return Err(format!("ambiguous dictionaries for {}", target.notation()));
            }
            found = Some((key, d.requires.iter().map(|p| p.subst(&b)).collect()))
        }
    }
    found.ok_or_else(|| format!("no dictionary for {}", target.notation()))
}
