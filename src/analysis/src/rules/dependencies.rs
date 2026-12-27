//! Proof dependencies include failed searches. Traverse both theories because
//! removing a premise can remove the only path to the old conclusion.
use super::*;

pub(crate) fn key(name: &str) -> String {
    format!("#predicate:{name}")
}

impl Rules {
    pub(crate) fn changed_predicates(&self, next: &Self) -> Option<BTreeSet<String>> {
        if self.definitions != next.definitions {
            return None;
        }
        if std::ptr::eq(self, next) || self.program == next.program {
            return Some(BTreeSet::new());
        }
        let mut reverse = BTreeMap::<&str, BTreeSet<&str>>::new();
        let mut work = Vec::new();
        for (id, clause) in self.program.iter().chain(&next.program) {
            let result = clause.head.first()?.text().ok()?;
            // A change to projection, call, import or effect semantics needs
            // broader invalidation. 'want' is a generated demand relation.
            if !result.starts_with(|c: char| c.is_ascii_uppercase()) && result != "want" {
                return None;
            }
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
            if changed.insert(key(name))
                && let Some(readers) = reverse.get(name)
            {
                work.extend(readers);
            }
        }
        Some(changed)
    }
}
