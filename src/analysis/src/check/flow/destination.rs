//! A saved lvalue has a storage identity and a path. Evaluation of a
//! later operand must never cause a subscript expression to run again.
use super::store::{Strength, Writer};
use super::*;

#[derive(Clone, PartialEq, Eq)]
enum Selector {
    Key(Option<String>),
    Index(Option<isize>),
}

impl Selector {
    fn overlaps(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Key(a), Self::Key(b)) => a.is_none() || b.is_none() || a == b,
            (Self::Index(a), Self::Index(b)) => a.is_none() || b.is_none() || a == b,
            _ => false,
        }
    }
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
fn visit(
    ty: &mut Ty,
    path: &[Selector],
    strength: Strength,
    change: &impl std::ops::Fn(&mut Ty, Strength),
) {
    use Strength::Possible;
    let Some((first, tail)) = path.split_first() else {
        change(ty, strength);
        return;
    };
    if let Union(arms) = ty {
        *ty = std::mem::take(arms)
            .into_iter()
            .fold(Never, |joined, mut arm| {
                visit(&mut arm, path, Possible, change);
                joined.join(arm)
            });
        return;
    }
    match (ty, first) {
        (Hash(t), Selector::Key(_)) | (Array(t), Selector::Index(_)) => {
            visit(t, tail, Possible, change)
        }
        (Record(fs) | Open(fs, _), Selector::Key(key)) => {
            if let Some(k) = key {
                let field = fs.entry(k.clone()).or_insert((Undef, strength == Possible));
                visit(&mut field.0, tail, strength, change);
            } else {
                for (t, _) in fs.values_mut() {
                    visit(t, tail, Possible, change);
                }
            }
        }
        (Tuple(ts) | TupleRef(ts), Selector::Index(index)) => {
            if let Some(i) = index.and_then(|i| offset(i, ts.len()))
                && let Some(t) = ts.get_mut(i)
            {
                visit(t, tail, strength, change);
            } else {
                for t in ts {
                    visit(t, tail, Possible, change);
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

    // Copying a reference into a field shares the referent, not the
    // containing slots. Replacing that field must not overwrite the child.
    pub(in crate::check) fn link_references(&mut self, to: Expr<'_>, rhs: Expr<'_>) {
        let rhs = crate::ir::value_site(rhs);
        if let Some(target) = self.destination(to) {
            self.link_value(target, rhs);
        }
    }

    fn link_value(&mut self, target: Destination, rhs: Expr<'_>) {
        match rhs.kind() {
            "anonymous_hash_expression" => {
                let items = rhs.first().map_or_else(Vec::new, Expr::list);
                let (pairs, []) = items.as_chunks::<2>() else {
                    return;
                };
                for [key, value] in pairs {
                    let mut field = target.clone();
                    let selector =
                        Selector::Key(crate::extension::literal(*key).map(str::to_owned));
                    field.bound = target
                        .bound
                        .as_ref()
                        .and_then(|t| project(t, std::slice::from_ref(&selector)));
                    field.path.push(selector);
                    self.link_value(field, crate::ir::value_site(*value));
                }
            }
            "conditional_expression" => {
                for branch in ["consequent", "alternative"] {
                    if let Some(value) = rhs.field(branch) {
                        self.link_value(target.clone(), crate::ir::value_site(value));
                    }
                }
            }
            "scalar" | "hash_element_expression" | "array_element_expression" => {
                if let Some(source) = self.destination(rhs)
                    && !(source.direct() && target.direct())
                    && source.current(&self.env).is_some_and(|ty| {
                        ty.is_reference()
                            || matches!(ty, Union(ref arms) if arms.iter().any(Ty::is_reference))
                    })
                {
                    self.body.flow.link((target, source));
                }
            }
            _ => (),
        }
    }

    // Rewrite only the prefix identifying the shared container. A write
    // to p.child.v also reaches q.v when q was copied from p.child.
    fn destinations(&mut self, dest: Destination, site: crate::Span) -> Vec<Destination> {
        let mut targets = vec![dest];
        let mut cursor = 0;
        while cursor < targets.len() {
            for (left, right) in &self.body.flow.links {
                for (src, other) in [(left, right), (right, left)] {
                    let here = &targets[cursor];
                    if !here.writer.overlaps(&src.writer)
                        || here.path.len() < src.path.len()
                        || !here.path.iter().zip(&src.path).all(|(a, b)| a.overlaps(b))
                    {
                        continue;
                    }
                    let mut next = other.clone();
                    let suffix = &here.path[src.path.len()..];
                    if !suffix.is_empty() {
                        next.bound = next.bound.as_ref().and_then(|ty| project(ty, suffix));
                        next.path.extend_from_slice(suffix);
                    }
                    if targets.contains(&next) {
                        continue;
                    }
                    // Cyclic references can generate an infinite family of paths.
                    if targets.len() >= 256 {
                        self.out
                            .emit(site, "Unchecked", "reference paths exceed analysis budget");
                        return targets;
                    }
                    targets.push(next);
                }
            }
            cursor += 1;
        }
        targets
    }

    pub(in crate::check) fn field_aliases(&mut self, site: Expr<'_>, op: Store<'_>) {
        let delete = matches!(op, Store::Delete(_));
        if self.body.flow.links.is_empty() && !delete {
            return;
        }
        let Some(mut dest) = self.destination(site) else {
            return;
        };
        if !matches!(dest.path.pop(), Some(Selector::Key(_))) {
            return;
        }
        dest.bound = self
            .binding_bound(&dest.writer.key)
            .and_then(|t| project(t, &dest.path));
        let nested_delete = delete && !dest.direct();
        for (index, target) in self.destinations(dest, site.span()).into_iter().enumerate() {
            if index == 0 && !nested_delete {
                continue;
            }
            if let Some(Record(fields) | Open(fields, _)) = &target.bound
                && let Some(k) = site.field("key").and_then(crate::extension::literal)
                && let Some((bound, optional)) = fields.get(k)
            {
                if let Some(value) = op.stored() {
                    self.check_arg(site, bound, value, "shared field");
                } else if !optional {
                    self.out.emit(
                        site.span(),
                        "TypeMismatch",
                        format!("cannot delete required field {k}"),
                    );
                }
            }
            if self.env.iter().any(|(key, slot)| {
                target.writer.strength(key, slot).is_some()
                    && slot
                        .origins
                        .iter()
                        .any(|id| self.body.params.input_position(id).is_some())
            }) {
                self.observe(site, "shared argument write", &Event::Write.effects());
            }
            self.body.flow.facts = Default::default();
            for (slot, strength) in target
                .writer
                .targets(&mut self.env, &mut self.body.flow.writes)
            {
                let how = if index == 0 {
                    strength
                } else {
                    Strength::Possible
                };
                if target.path.is_empty() {
                    slot.invalidate_evidence(op, how);
                } else if !matches!(slot.shape.as_deref(), Some(relations::Shape::Instance(_))) {
                    slot.shape = None;
                }
                visit(&mut slot.current, &target.path, how, &|ty, how| {
                    records::store_record(ty, op.key(), op.stored(), true, how);
                });
                self.body.flow.record_store(slot.def.start, &slot.current);
            }
        }
    }

    pub(in crate::check) fn commit_array(&mut self, dest: Destination, updated: Ty) {
        let site = self
            .env
            .get(&dest.writer.key)
            .map_or(0..0, |slot| slot.def.clone());
        for (i, target) in self.destinations(dest, site).into_iter().enumerate() {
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
            visit(&mut slot.current, &path, strength, &|ty, how| {
                *ty = if how == Strength::Possible {
                    ty.clone().join(replacement.clone())
                } else {
                    replacement.clone()
                };
            });
            self.body.flow.record_store(slot.def.start, &slot.current);
        }
    }
}
