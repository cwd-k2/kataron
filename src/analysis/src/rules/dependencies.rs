//! Proof dependencies include failed searches. Traverse both theories because
//! removing a premise can remove the only path to the old conclusion.
use super::*;

pub(crate) fn key(name: &str) -> String {
    format!("#predicate:{name}")
}

impl Rules {
    pub(crate) fn changed_predicates(&self, next: &Self) -> Option<BTreeSet<String>> {
        if std::ptr::eq(self, next) {
            return Some(BTreeSet::new());
        }
        // Only a result projection can observe the static operator registry.
        // Regular static imports already have individual export dependencies.
        if self.operators != next.operators
            && self
                .program
                .values()
                .chain(next.program.values())
                .any(|c| matches!(c.head.first(),Some(Term::Atom(s)) if s == "result"))
        {
            return None;
        }
        if self.program == next.program {
            return Some(BTreeSet::new());
        }
        let mut reverse = BTreeMap::<&str, BTreeSet<&str>>::new();
        let mut work = Vec::new();
        for (id, clause) in self.program.iter().chain(&next.program) {
            let result = clause.head.first()?.text().ok()?;
            if self.program.get(id) != next.program.get(id) {
                work.push(result)
            }
            for row in &clause.body {
                reverse
                    .entry(row.first()?.text().ok()?)
                    .or_default()
                    .insert(result);
            }
        }
        let mut changed = BTreeSet::new();
        while let Some(name) = work.pop() {
            // Fall back only if the changed dependency cone actually reaches
            // a shared provider conclusion. Unrelated providers may coexist.
            if !name.starts_with(|c: char| c.is_ascii_uppercase()) && name != "want" {
                return None;
            }
            if changed.insert(key(name))
                && let Some(readers) = reverse.get(name)
            {
                work.extend(readers);
            }
        }
        Some(changed)
    }
}
