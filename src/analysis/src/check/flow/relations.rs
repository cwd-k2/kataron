//! Local dependencies between lexicals. Keys are declaration sites, so
//! shadowing never turns a fact about an outer binding into a new one.
use super::*;
#[derive(PartialEq, Eq)]
pub(in crate::check) enum Shape {
    Text(String),
    RecordLiteral(BTreeMap<String, bool>),
    Callback(BTreeMap<usize, Ty>),
    KeyList,
    Arguments(Vec<Ty>, Ty),
    List(index::results::ListShape),
    Words(Vec<String>),
    // A homogeneous hash can also have definitely written literal keys.
    Fields(BTreeMap<String, Ty>),
    Contains(String),
    Instance(index::Instance),
    // A field initialized to zero is only assigned after its companion
    // has become defined. The implication must survive every incoming edge.
    Zero(String, String),
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(in crate::check) enum Relation {
    #[default]
    None,
    DefinedWhen(usize),
    Repeated(usize),
    Last(usize),
    Index(usize),
    Below(usize),
    Nonnegative,
    LongerThan(usize),
    PresentAt(usize),
    Lookup(usize, bool),
    HashKey,
    KeyOf(usize),
    MinLength(usize, Option<isize>),
    Accumulator,
    DecimalPart,
    NumericIfNonempty,
}
impl Check<'_> {
    pub(in crate::check) fn id_of(&self, n: Expr<'_>) -> Option<usize> {
        self.env.get(&self.program.binding(n)).map(|s| s.def.start)
    }
    pub(in crate::check) fn forget(&mut self, key: &Binding) {
        if *key == Binding::Named("@_".into()) {
            self.body.params.change_arguments(Arguments::Modified);
        }
        if let Some(s) = self.env.get_mut(key) {
            let id = s.def.start;
            self.body
                .flow
                .facts
                .fields
                .retain(|(owner, _), _| *owner != id);
            if self.body.params.invocant == Some(id) {
                self.body.params.invocant = None;
            }
            s.witnesses = None;
            s.shape = None;
            s.relation = Relation::None;
            s.numeric = false;
            for v in self.env.values_mut() {
                if v.witnesses.as_ref().is_some_and(|ids| ids.contains(&id)) {
                    v.witnesses = None;
                }
                if matches!(v.relation,Relation::DefinedWhen(i)|Relation::Repeated(i)|Relation::Last(i)|Relation::PresentAt(i)|Relation::Lookup(i,_)|Relation::LongerThan(i)|Relation::Index(i)|Relation::KeyOf(i) if i == id)
                {
                    v.relation = Relation::None;
                }
            }
        }
    }
    pub(in crate::check) fn call_numeric(&self, n: Expr<'_>) -> NumericUse {
        self.body
            .tests
            .numeric_calls
            .get(&(n.span().start, n.span().end))
            .copied()
            .unwrap_or_default()
    }

    fn numeric_evidence(&self, n: Expr<'_>) -> NumericUse {
        if n.kind() == "number"
            || crate::extension::literal(n).is_some_and(crate::source::numeric_literal)
        {
            return NumericUse::Always;
        }
        if n.kind() == "scalar"
            && let Some(slot) = self.env.get(&self.program.binding(n))
        {
            if matches!(slot.current, Int | Num) {
                return NumericUse::Always;
            }
            if slot.relation == Relation::NumericIfNonempty
                || slot.numeric && slot.current.defined() == Str
            {
                return NumericUse::IfNonempty;
            }
        }
        self.call_numeric(n)
    }

    pub(in crate::check) fn return_numeric(&self, n: Expr<'_>) -> NumericUse {
        // The left operand contributes only on the true edge of ||.
        // Defined-or also admits an empty string and cannot use this rule.
        if matches!(n.get("operator"), "||" | "or")
            && let (Some(left), Some(right)) = (n.field("left"), n.field("right"))
            && self.numeric_evidence(left) >= NumericUse::IfNonempty
        {
            return self.numeric_evidence(right);
        }
        self.numeric_evidence(n)
    }

    pub(in crate::check) fn relate(&mut self, var: Expr<'_>, rhs: Expr<'_>) {
        if var.kind() == "array" && self.copy_positions(var, rhs) {
            return;
        }
        let relation = match (var.kind(), rhs.get("operator")) {
            ("scalar", _) if self.numeric_evidence(rhs) == NumericUse::IfNonempty => {
                Some(Relation::NumericIfNonempty)
            }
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
        let shape = if let Some(writes) = self.callback_changes(rhs) {
            Some(Shape::Callback(writes.clone()))
        } else if var.kind() == "array"
            && let Some(width) = self.list_shape(rhs)
        {
            Some(Shape::List(width))
        } else {
            let rhs = rhs.without_hashref_plus();
            match rhs.kind() {
                _ if var.kind() == "array"
                    && matches!(
                        self.iterator_relation(rhs),
                        Relation::KeyOf(_) | Relation::HashKey
                    ) =>
                {
                    Some(Shape::KeyList)
                }
                "string_literal" | "interpolated_string_literal" if rhs.text().len() <= 65538 => {
                    crate::extension::literal(rhs).map(|s| Shape::Text(s.into()))
                }
                "quoted_word_list" => Some(Shape::Words(
                    rhs.get("content")
                        .split_whitespace()
                        .map(str::to_owned)
                        .collect(),
                )),
                "anonymous_hash_expression" => {
                    let list = rhs.first().map_or_else(Vec::new, Expr::list);
                    let field = |v: &str| {
                        list.as_chunks::<2>()
                            .0
                            .iter()
                            .find(|p| p[1].text() == v)
                            .and_then(|p| crate::extension::literal(p[0]))
                            .map(str::to_owned)
                    };
                    field("0")
                        .zip(field("undef"))
                        .map(|(k, v)| Shape::Zero(k, v))
                }
                _ => self.instance(rhs).map(Shape::Instance),
            }
        };
        let shape = shape.or_else(|| {
            if var.kind() != "scalar" {
                return None;
            }
            let slot = self.env.get(&self.program.binding(var))?;
            if !matches!(slot.current, Record(_)) {
                return None;
            }
            self.literal_fields(rhs).map(Shape::RecordLiteral)
        });
        if let Some(s) = self.env.get_mut(&self.program.binding(var)) {
            s.shape = shape.map(std::sync::Arc::new);
            s.relation = relation.unwrap_or_default();
        }
    }
    pub(in crate::check) fn iterator_relation(&self, list: Expr<'_>) -> Relation {
        if list.kind() == "parenthesized_expression" && list.list().len() == 1 {
            return self.iterator_relation(list.first().unwrap());
        }
        if list.kind() == "array"
            && self
                .env
                .get(&self.program.binding(list))
                .is_some_and(|s| matches!(s.shape.as_deref(), Some(Shape::KeyList)))
        {
            // The original hash might have changed since the snapshot.
            return Relation::HashKey;
        }
        if self.standard_plan(list).is_some_and(|p| {
            p.steps
                .iter()
                .any(|s| matches!(s, crate::stdlib::Step::Transform(op) if op.permutes_input()))
        }) && let Some(input) = list.field("arguments")
        {
            return self.iterator_relation(input);
        }
        if matches!(
            crate::stdlib::environment::iteration(list),
            Some(crate::stdlib::environment::Iteration::Permutation(_))
        ) && let Some(input) = list.field("list")
        {
            return self.iterator_relation(input);
        }
        if self.standard_plan(list).is_some_and(|p| p.key_sequence) {
            let key = list
                .first()
                .map(|v| v.first().and_then(Expr::first).unwrap_or(v));
            return key
                .and_then(|v| {
                    self.id_of(v).or_else(|| {
                        let [stmt] = v.children()[..] else {
                            return None;
                        };
                        (v.kind() == "block" && stmt.kind() == "expression_statement")
                            .then(|| self.pure_map(stmt.first()?))
                            .flatten()
                    })
                })
                .map_or(Relation::HashKey, Relation::KeyOf);
        }
        if list.get("operator") == ".." && list.get("left") == "0" {
            if let Some(key) = list.field("right").and_then(|v| self.last_index_binding(v))
                && let Some(slot) = self.env.get(&key)
            {
                return Relation::Index(slot.def.start);
            }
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
    // A repeated nullary lookup with no effects has the same key set.
    // Restrict offsets to the current file so two definitions cannot collide.
    fn pure_map(&self, call: Expr<'_>) -> Option<usize> {
        if call.kind() != "function_call_expression"
            || call
                .field("arguments")
                .is_some_and(|v| !v.list().is_empty())
        {
            return None;
        }
        let f = self.lookup(call.get("function"))?;
        (f.def.file == self.path
            && f.sig.effects.as_ref().is_some_and(Effects::is_empty)
            && matches!(f.sig.ret, Hash(_)))
        .then_some(f.def.span.start)
    }
    pub(in crate::check) fn key_of(&self, key: Expr<'_>, owner: &Binding, base: Expr<'_>) -> bool {
        let Some(Relation::KeyOf(id)) =
            self.env.get(&self.program.binding(key)).map(|s| s.relation)
        else {
            return false;
        };
        self.env.get(owner).is_some_and(|slot| slot.def.start == id)
            || self.pure_map(base) == Some(id)
    }
    pub(in crate::check) fn assume_key(&mut self, field: Expr<'_>, defined: bool) {
        let (Some(base), Some(key)) = (field.first(), field.field("key")) else {
            return;
        };
        let owner = self.element_binding(field, base);
        let id = self.id_of(key);
        let Some(slot) = self.env.get_mut(&owner) else {
            return;
        };
        let Hash(elem) = &slot.current else { return };
        if let Some(id) = id.filter(|_| key.kind() == "scalar") {
            slot.relation =
                Relation::Lookup(id, defined || slot.relation == Relation::Lookup(id, true));
        } else if let Some(name) = crate::extension::literal(key) {
            let mut fields = match slot.shape.as_deref() {
                Some(Shape::Fields(old)) => old.clone(),
                None => BTreeMap::new(),
                _ => return,
            };
            let t = fields
                .entry(name.into())
                .or_insert_with(|| elem.as_ref().clone());
            if defined {
                *t = t.defined()
            }
            slot.shape = Some(std::sync::Arc::new(Shape::Fields(fields)));
        }
    }
    pub(in crate::check) fn assume_element(&mut self, element: Expr<'_>, defined: bool) {
        let (Some(base), Some(index)) = (element.first(), element.field("index")) else {
            return;
        };
        let array = self.element_binding(element, base);
        let id = self.id_of(index);
        if let Some(slot) = self.env.get_mut(&array) {
            if let Some(id) = id.filter(|_| defined && index.kind() == "scalar") {
                slot.relation = Relation::PresentAt(id);
            } else if let Some(i) = aggregate::decimal_offset(index.text()) {
                slot.require_length(i.unsigned_abs().saturating_add(usize::from(i >= 0)));
                if defined && let Relation::MinLength(_, ref mut offset) = slot.relation {
                    *offset = Some(i);
                }
            }
        }
    }
    pub(in crate::check) fn in_range(&self, array: &Binding, index: Expr<'_>) -> bool {
        let Some(slot) = self.env.get(array) else {
            return false;
        };
        match self
            .env
            .get(&self.program.binding(index))
            .map(|s| s.relation)
        {
            Some(Relation::Nonnegative) => {
                self.env.get(&self.program.binding(index)).is_some_and(|i| {
                    i.current == Int && slot.relation == Relation::LongerThan(i.def.start)
                })
            }
            Some(Relation::Below(limit)) => limit <= slot.minimum_length(),
            Some(Relation::Index(id)) => matches!(slot.relation,Relation::Repeated(a) if a==id),
            _ => false,
        }
    }
    pub(in crate::check) fn guarded_write(&mut self, cond: Expr<'_>, yes: Expr<'_>, value: &Ty) {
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
    pub(in crate::check) fn apply_guard(&mut self, cond: Expr<'_>) {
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
                if slot.relation == Relation::DefinedWhen(id)
                    || slot.witnesses.as_ref().is_some_and(|ids| ids.contains(&id))
                {
                    slot.current = slot.current.defined()
                }
            }
        }
    }
}

pub(super) fn witnesses(
    base: &Env,
    yes: &Env,
    no: &Env,
) -> Option<std::sync::Arc<BTreeSet<usize>>> {
    let ids: BTreeSet<_> = base
        .iter()
        .filter_map(|(k, s)| {
            if s.current != Undef || s.is_implicit() {
                return None;
            }
            let (a, b) = (yes.get(k)?, no.get(k)?);
            (s.def == a.def
                && s.def == b.def
                && b.current == Undef
                && !matches!(a.current, Undef | Never))
            .then_some(s.def.start)
        })
        .collect();
    (ids.len() > 1).then(|| std::sync::Arc::new(ids))
}
