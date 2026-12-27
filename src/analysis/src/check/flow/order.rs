//! Comparison and file-test facts valid along one control-flow path.
use super::*;
#[derive(Default, Clone, PartialEq)]
pub(in crate::check) struct Facts {
    pub(in crate::check) ambient: BTreeMap<Binding, BTreeSet<String>>,
    comparisons: Vec<(String, String, bool)>,
    pub(in crate::check) fields: BTreeMap<(usize, String), Ty>,
    pub(in crate::check) cache: Option<&'static str>,
    pub(in crate::check) version_sources: BTreeSet<String>,
}
fn comparison(s: &str) -> Option<(&str, &str, &str)> {
    ["<=", ">=", "==", "!=", "<", ">"]
        .into_iter()
        .find_map(|op| {
            let (x, y) = s.split_once(op)?;
            Some((x.trim(), op, y.trim()))
        })
}
fn term(s: &str) -> bool {
    s.parse::<i128>().is_ok() || s.strip_prefix('$').is_some_and(crate::source::identifier)
}
impl Facts {
    pub fn add(&mut self, text: &str, truth: bool) {
        if self.comparisons.len() >= 64 {
            return;
        }
        let Some((x, op, y)) = comparison(text) else {
            return;
        };
        if !term(x) || !term(y) {
            return;
        }
        let op = if truth {
            op
        } else {
            match op {
                "<" => ">=",
                "<=" => ">",
                ">" => "<=",
                ">=" => "<",
                "!=" => "==",
                _ => "!=",
            }
        };
        match op {
            "<" | "<=" => self.comparisons.push((x.into(), y.into(), op == "<")),
            ">" | ">=" => self.comparisons.push((y.into(), x.into(), op == ">")),
            "==" => {
                self.comparisons.push((x.into(), y.into(), false));
                self.comparisons.push((y.into(), x.into(), false))
            }
            _ => {}
        }
    }
    pub fn invalidate(&mut self, name: &str) {
        self.version_sources.retain(|s| !s.starts_with(name));
        self.comparisons.retain(|(a, b, _)| a != name && b != name)
    }
    // The caller holds one arm. A terminating alternative contributes
    // no evidence to the continuation.
    pub fn join_arm(&mut self, other: Self, here: &Ty, there: &Ty) {
        if *here == Never {
            *self = other;
        } else if *there != Never {
            self.common(&other);
        }
    }

    pub fn common(&mut self, other: &Self) {
        self.ambient.retain(|owner, keys| {
            keys.retain(|key| {
                other
                    .ambient
                    .get(owner)
                    .is_some_and(|rhs| rhs.contains(key))
            });
            !keys.is_empty()
        });
        self.fields.retain(|k, t| other.fields.get(k) == Some(t));
        if self.cache != other.cache {
            self.cache = None;
        }
        self.version_sources
            .retain(|k| other.version_sources.contains(k));
        self.comparisons
            .retain(|edge| other.comparisons.contains(edge))
    }
    fn reaches(&self, x: &str, y: &str, strict: bool) -> bool {
        let mut seen = BTreeSet::new();
        let mut pending = vec![(x, false)];
        while let Some((node, lt)) = pending.pop() {
            if !seen.insert((node, lt)) {
                continue;
            }
            if node == y && (lt || !strict) {
                return true;
            }
            if let (Ok(a), Ok(b)) = (node.parse::<i128>(), y.parse::<i128>())
                && (a < b || a == b && (lt || !strict))
            {
                return true;
            }
            for (src, dst, less) in &self.comparisons {
                if src == node {
                    pending.push((dst, lt || *less))
                } else if let (Ok(a), Ok(b)) = (node.parse::<i128>(), src.parse::<i128>())
                    && a < b
                {
                    pending.push((dst, true))
                }
            }
        }
        false
    }
    pub fn proves(&self, goal: &str) -> bool {
        goal.split("&&").all(|clause| {
            let Some((x, op, y)) = comparison(clause) else {
                return false;
            };
            if !term(x) || !term(y) {
                return false;
            }
            match op {
                "<" | "<=" => self.reaches(x, y, op == "<"),
                ">" | ">=" => self.reaches(y, x, op == ">"),
                "!=" => self.reaches(x, y, true) || self.reaches(y, x, true),
                _ => self.reaches(x, y, false) && self.reaches(y, x, false),
            }
        })
    }
}
pub(in crate::check) fn apply(text: &str, params: &[String], args: &[(Expr<'_>, Ty)]) -> String {
    let mut tail = text;
    let mut result = String::new();
    while let Some((pre, rest)) = tail.split_once('$') {
        result.push_str(pre);
        let n = rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(rest.len());
        let name = &rest[..n];
        if name == "_" {
            result.push_str("$_")
        } else if let Some((arg, _)) = params
            .iter()
            .position(|p| p.strip_prefix('$') == Some(name))
            .and_then(|i| args.get(i))
            .filter(|(n, _)| term(n.text()))
        {
            result.push_str(arg.text())
        } else {
            result.push('?')
        }
        tail = &rest[n..]
    }
    result.push_str(tail);
    result
}
impl Check<'_> {
    pub(in crate::check) fn known(&self, n: Expr<'_>, p: &str, got: &Ty) -> bool {
        let facts = &self.body.flow.facts;
        let mut local = facts.clone();
        let mut subject = got;
        while let Constraint(inner, post) = subject {
            if p == post {
                return true;
            }
            subject = inner;
            for fact in post.split("&&") {
                local.add(fact, true)
            }
            if local.proves(p) {
                return true;
            }
        }
        if n.kind() == "conditional_expression" {
            let (Some(cond), Some(a), Some(b)) = (
                n.field("condition"),
                n.field("consequent"),
                n.field("alternative"),
            ) else {
                return false;
            };
            return [(a, true), (b, false)].iter().all(|(v, yes)| {
                let mut branch = facts.clone();
                branch.add(cond.text(), *yes);
                branch.proves(&p.replace("$_", v.text()))
            });
        }
        term(n.text()) && facts.proves(&p.replace("$_", n.text()))
    }
}
