//! A saved lvalue has a storage identity and a path. Evaluation of a
//! later operand must never cause a subscript expression to run again.
use super::store::{Strength, Writer};
use super::*;

#[derive(Clone, PartialEq, Eq)]
enum Selector {
    Key(Option<String>),
    Index(Option<isize>),
}

#[derive(Clone, PartialEq, Eq)]
pub(in crate::check) struct Destination {
    writer: Writer,
    path: Vec<Selector>,
    pub bound: Option<Ty>,
}

impl Destination {
    pub fn current(&self, env: &Env) -> Option<Ty> {
        let slot = env.get(&self.writer.key)?;
        if self.writer.strength(&self.writer.key, slot) != Some(Strength::Definite) {
            return None;
        }
        project(&slot.current, &self.path)
    }

    pub fn direct(&self) -> bool {
        self.path.is_empty()
    }
}

fn offset(i: isize, n: usize) -> Option<usize> {
    if i < 0 {
        n.checked_sub(i.unsigned_abs())
    } else {
        Some(i as usize)
    }
}

fn project(ty: &Ty, path: &[Selector]) -> Option<Ty> {
    let Some((first, tail)) = path.split_first() else {
        return Some(ty.clone());
    };
    let next = match (ty, first) {
        (Hash(t), Selector::Key(_)) | (Array(t), Selector::Index(_)) => t.as_ref(),
        (Record(fs) | Open(fs, _), Selector::Key(Some(k))) => &fs.get(k)?.0,
        (Tuple(ts) | TupleRef(ts), Selector::Index(Some(i))) => ts.get(offset(*i, ts.len())?)?,
        _ => return None,
    };
    project(next, tail)
}

// Unknown subscripts and homogeneous containers select one of many
// children. A possible write preserves the old alternative at each leaf.
fn replace(ty: &mut Ty, path: &[Selector], value: &Ty, strength: Strength) {
    use Strength::Possible;
    let Some((first, tail)) = path.split_first() else {
        *ty = if strength == Possible {
            ty.clone().join(value.clone())
        } else {
            value.clone()
        };
        return;
    };
    if let Union(arms) = ty {
        *ty = std::mem::take(arms)
            .into_iter()
            .fold(Never, |joined, mut arm| {
                replace(&mut arm, path, value, Possible);
                joined.join(arm)
            });
        return;
    }
    match (ty, first) {
        (Hash(t), Selector::Key(_)) | (Array(t), Selector::Index(_)) => {
            replace(t, tail, value, Possible)
        }
        (Record(fs) | Open(fs, _), Selector::Key(key)) => {
            if let Some(k) = key {
                let field = fs.entry(k.clone()).or_insert((Undef, strength == Possible));
                replace(&mut field.0, tail, value, strength);
            } else {
                for (t, _) in fs.values_mut() {
                    replace(t, tail, value, Possible);
                }
            }
        }
        (Tuple(ts) | TupleRef(ts), Selector::Index(index)) => {
            if let Some(i) = index.and_then(|i| offset(i, ts.len()))
                && let Some(t) = ts.get_mut(i)
            {
                replace(t, tail, value, strength);
            } else {
                for t in ts {
                    replace(t, tail, value, Possible);
                }
            }
        }
        (other, _) => *other = Unknown,
    }
}

impl Check<'_> {
    pub(in crate::check) fn destination(&self, mut base: Expr<'_>) -> Option<Destination> {
        let mut key = self.program.binding(base);
        let mut path = Vec::new();
        while matches!(
            base.kind(),
            "hash_element_expression" | "array_element_expression"
        ) {
            let parent = base.first()?;
            key = self.element_binding(base, parent);
            path.push(if let Some(k) = base.field("key") {
                Selector::Key(crate::extension::literal(k).map(str::to_owned))
            } else {
                Selector::Index(aggregate::decimal_offset(base.get("index")))
            });
            base = parent;
        }
        path.reverse();
        let writer = Writer::capture(&self.env, key)?;
        let bound = self
            .binding_bound(&writer.key)
            .and_then(|t| project(t, &path));
        Some(Destination {
            writer,
            path,
            bound,
        })
    }

    // Remember possible sharing between two paths. Paths can outlive the
    // binding from which they were copied, so only ever widen through them.
    pub(super) fn link_arrays(&mut self, to: Expr<'_>, rhs: Expr<'_>) {
        if !matches!(
            rhs.kind(),
            "hash_element_expression" | "array_element_expression" | "anonymous_hash_expression"
        ) {
            return;
        }
        let Some(target) = self.destination(to) else {
            return;
        };
        if rhs.kind() == "anonymous_hash_expression" {
            let items = rhs.first().map_or_else(Vec::new, Expr::list);
            let (pairs, rest) = items.as_chunks::<2>();
            if !rest.is_empty() {
                return;
            }
            for [key, value] in pairs {
                if value.kind() == "scalar"
                    && let Some(k) = crate::extension::literal(*key)
                    && let Some(child) = Writer::capture(&self.env, self.program.binding(*value))
                    && matches!(self.env[&child.key].current, Array(_) | TupleRef(_))
                {
                    let mut parent = target.clone();
                    parent.bound = None;
                    parent.path.push(Selector::Key(Some(k.to_string())));
                    self.link_array_paths(
                        parent,
                        Destination {
                            writer: child,
                            path: Vec::new(),
                            bound: None,
                        },
                    );
                }
            }
        } else if matches!(self.env[&target.writer.key].current, Array(_) | TupleRef(_))
            && let Some(parent) = self.destination(rhs)
            && !parent.direct()
        {
            self.link_array_paths(parent, target);
        }
    }

    fn link_array_paths(&mut self, parent: Destination, target: Destination) {
        let edge = (parent, target);
        if !self.body.flow.array_links.contains(&edge) {
            self.body.flow.array_links.push(edge);
        }
    }

    pub(in crate::check) fn commit_array(&mut self, dest: Destination, updated: Ty) {
        let mut targets = vec![dest];
        let mut cursor = 0;
        while cursor < targets.len() {
            for (left, right) in &self.body.flow.array_links {
                for (src, other) in [(left, right), (right, left)] {
                    let here = &targets[cursor];
                    if here.path == src.path
                        && here.writer.overlaps(&src.writer)
                        && !targets.contains(other)
                    {
                        targets.push(other.clone());
                    }
                }
            }
            cursor += 1;
        }
        for (i, target) in targets.into_iter().enumerate() {
            self.publish_array(target, &updated, i != 0);
        }
    }

    fn publish_array(&mut self, dest: Destination, updated: &Ty, indirect: bool) {
        let Destination {
            writer,
            path,
            bound,
        } = dest;
        let value = match &bound {
            Some(t @ Array(_)) if !indirect => t,
            _ => updated,
        };
        // Invalidate dependencies before borrowing the slots for publication.
        let keys: Vec<_> = self
            .env
            .iter()
            .filter_map(|(k, s)| writer.strength(k, s).map(|_| k.clone()))
            .collect();
        for key in keys {
            self.forget(&key);
        }
        self.body.flow.facts = Default::default();
        for (slot, strength) in writer.targets(&mut self.env, &mut self.body.flow.writes) {
            let as_reference;
            let replacement = if path.is_empty()
                && let Tuple(ts) = &value
                && !matches!(slot.current, Tuple(_))
            {
                as_reference = ts.iter().cloned().fold(Never, Ty::join).array();
                &as_reference
            } else {
                value
            };
            let strength = if indirect {
                Strength::Possible
            } else {
                strength
            };
            replace(&mut slot.current, &path, replacement, strength);
            self.body.flow.record_store(slot.def.start, &slot.current);
        }
    }
}
