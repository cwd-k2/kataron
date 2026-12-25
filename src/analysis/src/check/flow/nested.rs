//! A named sub inside a block can share an initially empty pad with
//! sibling subs. Follow direct calls from the visible entry points using
//! the normal expression transfer functions, independently of source order.
use super::*;
type Input = BTreeMap<usize, Ty>;
pub(in crate::check) type Entries = BTreeMap<String, Input>;

#[derive(Clone, Default)]
pub(in crate::check) struct Probe {
    receiver: Option<usize>,
    initial: Input,
    names: BTreeSet<String>,
    calls: Entries,
}

fn merge(target: &mut Input, incoming: Input) -> bool {
    let mut changed = false;
    for (site, t) in incoming {
        let old = target.entry(site).or_insert(Never);
        let joined = old.clone().join(t);
        if *old != joined {
            *old = joined;
            changed = true;
        }
    }
    changed
}

fn receiver(sub: Expr<'_>) -> Option<Expr<'_>> {
    index::params(sub)
        .first()
        .and_then(|p| p.child("scalar"))
        .or_else(|| index::implicit_parameters(sub).first().copied())
}
impl Probe {
    pub(in crate::check) fn on_receiver(&self, slot: Option<&Slot>) -> bool {
        slot.is_some_and(|s| Some(s.def.start) == self.receiver)
    }
    pub(in crate::check) fn record(&mut self, name: &str, env: &Env) {
        if !self.names.contains(name) {
            return;
        }
        let mut input = self.initial.clone();
        for slot in env.values() {
            if let Some(t) = input.get_mut(&slot.def.start) {
                *t = slot.current.clone();
            }
        }
        merge(self.calls.entry(name.into()).or_default(), input);
    }
}

pub(in crate::check) fn enter(env: &mut Env, input: &Input) {
    for slot in env.values_mut() {
        if let Some(ty) = input.get(&slot.def.start) {
            slot.current = ty.clone();
        }
    }
}

impl Check<'_> {
    pub(in crate::check) fn sibling_entries(&mut self, stmts: &[Expr<'_>]) -> Entries {
        let mut entries = Entries::new();
        if self.body.preview {
            return entries;
        }
        let subs: BTreeMap<_, _> = stmts
            .iter()
            .copied()
            .filter(|s| s.kind() == "subroutine_declaration_statement")
            .map(|s| (s.get("name").to_owned(), s))
            .collect();
        if !(2..=128).contains(&subs.len()) {
            return entries;
        }
        let initial: Input = self
            .env
            .values()
            .filter(|s| !s.is_implicit() && s.current == Undef)
            .map(|s| (s.def.start, Undef))
            .collect();
        if initial.is_empty() || initial.len() > 128 {
            return entries;
        }
        let names: BTreeSet<_> = subs.keys().cloned().collect();
        let mut queue = names.clone();
        for (name, sub) in &subs {
            let invocant = receiver(*sub);
            let mut pending = vec![*sub];
            while let Some(node) = pending.pop() {
                let called = if invocant.is_some_and(|v| node.get("invocant") == v.text()) {
                    node.get("method")
                } else {
                    node.get("function")
                };
                if called != name {
                    queue.remove(called);
                }
                pending.extend(node.children());
            }
        }
        for name in &queue {
            entries.insert(name.clone(), initial.clone());
        }
        let mut scratch = Report::default();
        scratch.storage.clone_from(&self.out.storage);
        let saved = self.env.clone();
        let body = std::mem::take(&mut self.body);
        let arrays = self.array_items.clone();
        let constants = self.constants.clone();
        std::mem::swap(self.out, &mut scratch);
        self.body.preview = true;
        let mut budget = 4 * subs.len();
        while let Some(name) = queue.pop_first() {
            if budget == 0 {
                entries.clear();
                break;
            }
            budget -= 1;
            self.env.clone_from(&saved);
            enter(&mut self.env, &entries[&name]);
            self.body.probe = Some(Probe {
                receiver: receiver(subs[&name]).map(|v| v.span().start),
                initial: initial.clone(),
                names: names.clone(),
                ..Default::default()
            });
            self.closure(subs[&name], &[]);
            for (called, input) in self.body.probe.take().unwrap().calls {
                if merge(entries.entry(called.clone()).or_default(), input) {
                    queue.insert(called);
                }
            }
        }
        std::mem::swap(self.out, &mut scratch);
        self.env = saved;
        self.body = body;
        self.constants = constants;
        self.array_items = arrays;
        entries
    }
}
