//! Presence and present values are independent. Calls refine a local copy
//! of this evidence. Stores affect the live state of each possible alias.
use super::store::Strength;
use super::*;
use index::results::FieldTest;

// Absence is distinct from a present undef. Never denotes an empty set
// of present values, so a branch is dead only if absence is excluded too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::check) struct FieldState {
    pub(in crate::check) absent: bool,
    pub(in crate::check) present: Ty,
}

impl FieldState {
    pub(in crate::check) fn possible(&self) -> bool {
        self.absent || self.present != Never
    }

    pub(in crate::check) fn split(self, test: FieldTest) -> (Self, Self) {
        let (yes, no) = match test {
            FieldTest::Exists => (self.present, Never),
            FieldTest::Defined => {
                let no = if self.present == Never || self.present.definitely_defined() {
                    Never
                } else {
                    Undef
                };
                (self.present.defined(), no)
            }
        };
        (
            Self {
                absent: false,
                present: yes,
            },
            Self {
                absent: self.absent,
                present: no,
            },
        )
    }

    pub(in crate::check) fn value(self) -> Ty {
        if self.absent {
            self.present.nullable()
        } else {
            self.present
        }
    }
}

// A field is the set of its possible present values plus an independent
// missing bit. A weak write includes the path where the target was different.
fn updated_field(old: &(Ty, bool), store: Option<&Ty>, strength: Strength) -> (Ty, bool) {
    let mut next = FieldState {
        present: store.cloned().unwrap_or(Never),
        absent: store.is_none(),
    };
    if strength == Strength::Possible {
        next.present = next.present.join(old.0.clone());
        next.absent |= old.1;
    }
    (next.present, next.absent)
}

pub(super) fn store_record(
    ty: &mut Ty,
    key: Option<&str>,
    store: Option<&Ty>,
    extend: bool,
    strength: Strength,
) {
    match ty {
        Record(_) | Open(..) => update_record(ty, key, store, extend, strength),
        Union(arms) => {
            *ty = std::mem::take(arms)
                .into_iter()
                .fold(Never, |result, mut arm| {
                    store_record(&mut arm, key, store, extend, strength);
                    result.join(arm)
                });
        }
        Hash(inner) if let Some(value) = store => {
            **inner = inner.as_ref().clone().join(value.clone())
        }
        _ => (),
    }
}

pub(super) fn update_record(
    ty: &mut Ty,
    key: Option<&str>,
    store: Option<&Ty>,
    extend: bool,
    strength: Strength,
) {
    let Some(name) = key else {
        *ty = Unknown;
        return;
    };
    let key = name.trim_matches(['\'', '"']);
    let (Record(fs) | Open(fs, _)) = ty else {
        unreachable!()
    };
    if let Some(old) = fs.get_mut(key) {
        *old = updated_field(old, store, strength);
    } else if extend && !key.contains(['$', '@', '{', '}']) {
        fs.insert(
            key.to_owned(),
            updated_field(&(Never, true), store, strength),
        );
    } else if extend {
        // A computed key can replace a previously known field.
        let elem = fs
            .values()
            .map(|(v, _)| v.clone())
            .fold(store.cloned().unwrap_or(Undef), Ty::join);
        *ty = Hash(Box::new(elem));
    }
}

impl Check<'_> {
    // Reads join alternatives. A write must satisfy every possible storage
    // contract, regardless of which declaration happens to come first.
    pub(in crate::check) fn record_contracts<'a>(
        &'a self,
        binding: &Binding,
    ) -> impl Iterator<Item = &'a crate::types::Fields> {
        self.env
            .get(binding)
            .into_iter()
            .flat_map(|slot| {
                self.out
                    .storage
                    .get(&slot.def.start)
                    .into_iter()
                    .chain(slot.referent.as_deref())
                    .chain(
                        slot.origins
                            .iter()
                            .filter_map(|id| self.out.storage.get(id)),
                    )
            })
            .filter_map(|ty| match ty {
                Record(fields) | Open(fields, _) => Some(fields),
                _ => None,
            })
    }

    pub(in crate::check) fn record_write_type(
        &mut self,
        binding: &Binding,
        site: Expr<'_>,
        key: &str,
    ) -> Option<Ty> {
        let mut targets = vec![];
        let mut missing = None;
        for fields in self.record_contracts(binding) {
            let Some((ty, _)) = fields.get(key) else {
                missing = Some(fields.clone());
                break;
            };
            if !targets.contains(ty) {
                targets.push(ty.clone());
            }
        }
        if let Some(fields) = missing {
            self.out.unknown_field(site.span(), site, key, &fields);
            return Some(Unknown);
        }
        match targets.len() {
            0 => None,
            1 => targets.pop(),
            _ => Some(Intersection(targets)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The oracle either replaces one concrete field or leaves it
    // untouched. Abstract only after enumerating both possibilities.
    #[test]
    fn field_writes_cover_concrete_alias_choices() {
        let states = [None, Some(Undef), Some(Int), Some(Str)];
        let summarize = |mask: usize| {
            let mut ty = Never;
            for (i, state) in states.iter().enumerate() {
                if mask & (1 << i) != 0
                    && let Some(t) = state
                {
                    ty = ty.join(t.clone());
                }
            }
            (ty, mask & 1 != 0)
        };
        for mask in 1..16 {
            for (i, new) in states.iter().enumerate() {
                for strength in [Strength::Definite, Strength::Possible] {
                    let mut result = 0;
                    for j in 0..4 {
                        if mask & (1 << j) != 0 {
                            for same in [true, false] {
                                if same || strength == Strength::Possible {
                                    result |= 1 << if same { i } else { j };
                                }
                            }
                        }
                    }
                    assert_eq!(
                        updated_field(&summarize(mask), new.as_ref(), strength),
                        summarize(result)
                    );
                }
            }
        }
    }

    // Enumerate all subsets of {missing, undef, integer, text}. The
    // independent oracle filters concrete cases before abstraction.
    #[test]
    fn guard_partitions_match_concrete_lookup() {
        let concrete = [None, Some(Undef), Some(Int), Some(Str)];
        let abstract_set = |mask: usize| {
            let mut present = Never;
            for (i, ty) in concrete.iter().enumerate() {
                if mask & (1 << i) != 0
                    && let Some(t) = ty
                {
                    present = present.join(t.clone());
                }
            }
            FieldState {
                absent: mask & 1 != 0,
                present,
            }
        };
        for mask in 0..(1 << concrete.len()) {
            for test in [FieldTest::Defined, FieldTest::Exists] {
                let mut passing = 0;
                for (i, value) in concrete.iter().enumerate() {
                    let pass = match test {
                        FieldTest::Exists => value.is_some(),
                        FieldTest::Defined => !matches!(value, None | Some(Undef)),
                    };
                    if pass {
                        passing |= 1 << i;
                    }
                }
                let (yes, no) = abstract_set(mask).split(test);
                assert_eq!(yes, abstract_set(mask & passing));
                assert_eq!(no, abstract_set(mask & !passing));
                assert_eq!(yes.possible(), mask & passing != 0);
                assert_eq!(no.possible(), mask & !passing != 0);
            }
        }
    }
}
