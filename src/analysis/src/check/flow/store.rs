//! Commit writes after evaluating the lvalue and its inputs. A writer's
//! origins and identity must be read before any affected slot is changed.
use super::records::update_record;
use super::*;

#[derive(Clone, Copy)]
pub(in crate::check) enum Store<'a> {
    Dereference(&'a Ty),
    Element(Option<&'a str>, &'a Ty),
    Delete(Option<&'a str>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Strength {
    Definite,
    Possible,
}

// Select the same targets for a direct field and a longer record path.
// Disjoint slots are skipped. Missing identities cannot prove equality.
pub(super) fn targets<'a>(
    env: &'a mut Env,
    writes: &mut BTreeSet<usize>,
    writer: Binding,
) -> Option<impl Iterator<Item = (&'a mut Slot, Strength)> + use<'a>> {
    let source = Writer::capture(env, writer)?;
    Some(source.targets(env, writes))
}

// Preserve the identity selected before evaluating later operands. A
// reassigned scalar may no longer be one of the original destinations.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Writer {
    pub key: Binding,
    origins: BTreeSet<usize>,
    identity: Option<usize>,
}

impl Writer {
    pub fn capture(env: &Env, key: Binding) -> Option<Self> {
        let slot = env.get(&key)?;
        Some(Self {
            key,
            origins: slot.origins.clone(),
            identity: slot.identity,
        })
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        !self.origins.is_disjoint(&other.origins)
    }

    pub fn strength(&self, key: &Binding, slot: &Slot) -> Option<Strength> {
        if *key == self.key && slot.identity == self.identity && slot.origins == self.origins {
            return Some(Strength::Definite);
        }
        if slot.origins.is_disjoint(&self.origins) {
            return None;
        }
        Some(
            if self.identity.is_some() && slot.identity == self.identity {
                Strength::Definite
            } else {
                Strength::Possible
            },
        )
    }

    pub fn targets<'a>(
        self,
        env: &'a mut Env,
        writes: &mut BTreeSet<usize>,
    ) -> impl Iterator<Item = (&'a mut Slot, Strength)> + use<'a> {
        writes.extend(&self.origins);
        env.iter_mut().filter_map(move |(k, slot)| {
            let strength = self.strength(k, slot)?;
            Some((slot, strength))
        })
    }
}

impl<'a> Store<'a> {
    fn key(self) -> Option<&'a str> {
        match self {
            Self::Dereference(_) => None,
            Self::Element(key, _) | Self::Delete(key) => key,
        }
    }

    // Only a record can distinguish a deleted key from a stored undef.
    fn stored(self) -> Option<&'a Ty> {
        match self {
            Self::Dereference(t) | Self::Element(_, t) => Some(t),
            Self::Delete(_) => None,
        }
    }
}

impl Check<'_> {
    pub(in crate::check) fn write_binding(&mut self, binding: Binding, op: Store<'_>) {
        if binding == Binding::Named("@_".into()) {
            self.body.params.change_arguments(Arguments::Modified);
        }
        let extend = !matches!(op, Store::Dereference(_)) && self.binding_bound(&binding).is_none();
        let Some(affected) = targets(&mut self.env, &mut self.body.flow.writes, binding) else {
            return;
        };
        self.body.flow.facts = Default::default();
        for (slot, strength) in affected {
            if extend && let Some(ty) = self.out.hash_writes.get_mut(&slot.def.start) {
                *ty = ty.clone().join(op.stored().unwrap_or(&Undef).clone());
            }
            slot.invalidate_evidence(op, strength);
            slot.apply_store(op, extend, strength);
            self.body.flow.record_store(slot.def.start, &slot.current);
        }
    }
}

impl Slot {
    fn invalidate_evidence(&mut self, op: Store<'_>, strength: Strength) {
        let key = op.key();
        let store = op.stored();
        let value = store.unwrap_or(&Undef);
        let element = !matches!(op, Store::Dereference(_));
        let prior_shape = self.shape.clone();
        self.shape = match (self.shape.as_deref(), key, &self.current) {
            (Some(relations::Shape::Instance(_)), _, _) if element => self.shape.clone(),
            (Some(relations::Shape::RecordLiteral(keys)), Some(k), Record(_))
                if element && crate::source::identifier(k.trim_matches(['\'', '"'])) =>
            {
                let mut keys = keys.clone();
                let key = k.trim_matches(['\'', '"']);
                if store.is_none() {
                    keys.remove(key);
                } else {
                    // Never reuse a numeric-string observation after replacement.
                    keys.insert(key.to_owned(), false);
                }
                (keys.len() <= 64)
                    .then(|| std::sync::Arc::new(relations::Shape::RecordLiteral(keys)))
            }
            (prior, Some(k), Hash(_))
                if element
                    && matches!(value, Int | Num | Str | Bool | Undef)
                    && !k.contains(['$', '@', '{', '}', '\\']) =>
            {
                let mut fields = match prior {
                    Some(relations::Shape::Fields(map)) => map.clone(),
                    _ => BTreeMap::new(),
                };
                if fields.len() >= 64 {
                    fields.clear();
                }
                fields.insert(k.trim_matches(['\'', '"']).to_owned(), value.clone());
                Some(std::sync::Arc::new(relations::Shape::Fields(fields)))
            }
            (Some(relations::Shape::Zero(flag, dep)), Some(name), Record(fs))
                if name == dep
                    && value.defined() == *value
                    && !value.uncertain()
                    && *value != Undef
                    || name == flag
                        && fs.get(dep).is_some_and(|(t, opt)| {
                            !opt && !t.uncertain() && *t != Undef && t.defined() == *t
                        }) =>
            {
                self.shape.clone()
            }
            _ => None,
        };
        if strength == Strength::Possible && self.shape != prior_shape {
            self.shape = None;
        }
        // A store at an array offset cannot shrink its dense prefix.
        self.relation = match (&self.current, self.relation) {
            (Array(_), Relation::MinLength(len, _)) if element => Relation::MinLength(len, None),
            _ => Relation::None,
        };
        self.numeric = false;
    }

    fn apply_store(&mut self, op: Store<'_>, extend: bool, strength: Strength) {
        let key = op.key();
        let store = op.stored();
        let value = store.unwrap_or(&Undef);
        let element = !matches!(op, Store::Dereference(_));
        match &mut self.current {
            Record(_) | Open(..) => {
                update_record(&mut self.current, key, store, extend, strength);
            }
            Union(arms) if arms.iter().all(|t| matches!(t, Record(_) | Open(..))) => {
                let mut result = Never;
                for mut arm in std::mem::take(arms) {
                    update_record(&mut arm, key, store, extend, strength);
                    result = result.join(arm);
                }
                self.current = result;
            }
            ScalarRef(t) => **t = value.clone(),
            Array(t) | Hash(t) if extend => **t = t.as_ref().clone().join(value.clone()),
            Tuple(items) | TupleRef(items) if extend => {
                if let Some(i) = key
                    .and_then(|i| i.parse::<usize>().ok())
                    .filter(|i| *i <= items.len())
                {
                    if i == items.len() {
                        items.push(value.clone())
                    } else {
                        items[i] = value.clone()
                    }
                } else {
                    self.current = items.iter().cloned().fold(value.clone(), Ty::join).array()
                }
            }
            Array(t) | Hash(t) if value.uncertain() => **t = Unknown,
            Array(_) | Hash(_) | TupleRef(_) | Tuple(_) => {}
            // Changing a field leaves the blessed container's class intact.
            Object(_) | Generic(..) if element => {}
            // A write through an unknown reference does not give the
            // container the type of its new element.
            _ if element => self.current = Unknown,
            _ => self.current = value.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_is_definite_even_after_a_join_loses_its_identity() {
        for identity in [None, Some(9)] {
            let mut env = Env::new();
            for (i, origin, id) in [
                (1, 9, identity),
                (2, 9, identity),
                (3, 9, Some(8)),
                (4, 7, Some(7)),
            ] {
                let mut slot = Slot::implicit(Unknown);
                slot.def = i..i + 1;
                slot.origins.insert(origin);
                slot.identity = id;
                env.insert(Binding::Named(i.to_string()), slot);
            }
            let mut writes = BTreeSet::new();
            let affected: Vec<_> = targets(&mut env, &mut writes, Binding::Named("1".into()))
                .unwrap()
                .map(|(slot, strength)| (slot.def.start, strength))
                .collect();
            let copy = if identity.is_some() {
                Strength::Definite
            } else {
                Strength::Possible
            };
            assert_eq!(
                affected,
                [(1, Strength::Definite), (2, copy), (3, Strength::Possible)]
            );
            assert_eq!(writes, BTreeSet::from([9]));
        }
    }
}
