//! Local dependencies between lexicals. Keys are declaration sites, so
//! shadowing never turns a fact about an outer binding into a new one.
use super::*;
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Relation {
    #[default]
    None,
    DefinedWhen(usize),
    Repeated(usize),
    Last(usize),
    Index(usize),
    HashKey,
    Nonempty,
}
impl Check<'_> {
    fn id_of(&self, n: Expr<'_>) -> Option<usize> {
        self.env.get(&self.program.binding(n)).map(|s| s.def.start)
    }
    pub(super) fn forget(&mut self, key: &Binding) {
        if let Some(s) = self.env.get_mut(key) {
            let id = s.def.start;
            s.relation = Relation::None;
            s.numeric = false;
            for v in self.env.values_mut() {
                if matches!(v.relation,Relation::DefinedWhen(i)|Relation::Repeated(i)|Relation::Last(i)|Relation::Index(i) if i == id)
                {
                    v.relation = Relation::None;
                }
            }
        }
    }
    pub(super) fn relate(&mut self, var: Expr<'_>, rhs: Expr<'_>) {
        let relation = match (var.kind(), rhs.get("operator")) {
            ("array", "x")
                if lists::spread_node(rhs)
                    && rhs.field("left").is_some_and(|l| l.list().len() == 1) =>
            {
                rhs.field("right")
                    .and_then(|v| self.id_of(v))
                    .map(Relation::Repeated)
            }
            ("scalar", "-") if rhs.get("right") == "1" => rhs
                .field("left")
                .and_then(|v| self.id_of(v))
                .map(Relation::Last),
            _ => None,
        };
        if let Some(s) = self.env.get_mut(&self.program.binding(var)) {
            s.relation = relation.unwrap_or_default();
        }
    }
    pub(super) fn iterator_relation(&self, list: Expr<'_>) -> Relation {
        if list.kind() == "sort_expression" {
            if let Some(input) = list.field("list") {
                return self.iterator_relation(input);
            }
        }
        if matches!(self.program.instruction(list).op, Op::Builtin("keys")) {
            return Relation::HashKey;
        }
        if list.get("operator") == ".." && list.get("left") == "0" {
            if let Some(Relation::Last(count)) = list
                .field("right")
                .and_then(|v| self.env.get(&self.program.binding(v)))
                .map(|s| s.relation)
            {
                return Relation::Index(count);
            }
        }
        Relation::None
    }
    pub(super) fn in_range(&self, array: &Binding, index: Expr<'_>) -> bool {
        matches!((self.env.get(array).map(|s|s.relation), self.env.get(&self.program.binding(index)).map(|s|s.relation)),(Some(Relation::Repeated(a)),Some(Relation::Index(b))) if a==b)
    }
    pub(super) fn guarded_write(&mut self, cond: Expr<'_>, yes: Expr<'_>, value: &Ty) {
        if cond.kind() == "scalar"
            && yes.kind() == "assignment_expression"
            && yes.get("operator") == "="
            && !value.uncertain()
            && !matches!(value, Undef | Never)
            && value.defined() == *value
        {
            let Some(id) = self.id_of(cond) else {
                return;
            };
            if let Some(slot) = yes
                .field("left")
                .and_then(|l| self.env.get_mut(&self.program.binding(l)))
                .filter(|slot| slot.def.start != id)
            {
                slot.relation = Relation::DefinedWhen(id);
            }
        }
    }
    pub(super) fn apply_guard(&mut self, cond: Expr<'_>) {
        let test = if matches!(cond.get("operator"), "<" | ">" | "!=") && cond.get("right") == "0" {
            cond.field("left").unwrap_or(cond)
        } else {
            cond
        };
        if test.kind() == "scalar" {
            let Some(id) = self.id_of(test) else {
                return;
            };
            for slot in self.env.values_mut() {
                if slot.relation == Relation::DefinedWhen(id) {
                    slot.current = slot.current.defined()
                }
            }
        }
    }
}
