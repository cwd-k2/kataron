//! Lower a subscript chain to one storage root and a leaf-first path.
//! Resolve keys once. Each candidate root keeps its own sibling fields.
use super::store::{Strength, targets};
use super::*;

impl Check<'_> {
    pub(in crate::check) fn store_element(&mut self, n: Expr<'_>, value: &Ty) {
        self.body.flow.facts.fields.clear();
        if let Some(key) = n.field("key") {
            self.field_aliases(n, Store::Element(Some(key.text()), value));
        }
        let mut path = vec![n];
        let mut node = n;
        while let Some(base) = node.first() {
            if matches!(
                base.kind(),
                "hash_element_expression" | "array_element_expression"
            ) {
                path.push(base);
                node = base;
                continue;
            }
            let binding = self.element_binding(node, base);
            if self.env.get(&binding).is_some_and(|s| {
                s.origins
                    .iter()
                    .any(|id| self.body.params.input_position(id).is_some())
            }) {
                self.observe(n, "argument element write", &Event::Write.effects());
            }
            if path.len() == 1 {
                let key = node
                    .field("key")
                    .or_else(|| node.field("index"))
                    .map(|v| v.text());
                self.write_binding(binding, Store::Element(key, value));
            } else if self.binding_bound(&binding).is_none()
                && let Some(index) = node.field("key")
            {
                self.store_path(binding, index, &path, value);
            }
            return;
        }
    }

    fn store_path(&mut self, binding: Binding, index: Expr<'_>, path: &[Expr<'_>], value: &Ty) {
        let keys = if let Some(key) = crate::extension::literal(index) {
            Some(vec![key.to_owned()])
        } else {
            match self
                .env
                .get(&self.program.binding(index))
                .and_then(|v| v.shape.as_deref())
            {
                Some(relations::Shape::Words(keys)) => Some(keys.clone()),
                _ => None,
            }
        };

        let Some(affected) = targets(&mut self.env, &mut self.body.flow.writes, binding) else {
            return;
        };
        for (slot, strength) in affected {
            let Some(updated) = rebuild(&slot.current, keys.as_deref(), path, value, strength)
            else {
                continue;
            };
            slot.current = updated;
            self.body.flow.record_store(slot.def.start, &slot.current);
            if !matches!(slot.shape.as_deref(), Some(relations::Shape::Instance(_))) {
                slot.shape = None;
            }
        }
    }
}

// Build off to the side. Do not publish a partial path if one key fails.
fn rebuild(
    root: &Ty,
    keys: Option<&[String]>,
    path: &[Expr<'_>],
    value: &Ty,
    strength: Strength,
) -> Option<Ty> {
    let mut updated = root.clone();
    match &mut updated {
        Hash(_) => {
            update_path(&mut updated, path, value, strength).then_some(())?;
        }
        Record(fields) => {
            let weak = strength == Strength::Possible;
            let (_, tail) = path.split_last()?;
            for key in keys? {
                let (child, optional) = fields.entry(key.clone()).or_insert((Undef, weak));
                *optional &= weak;
                if !update_path(child, tail, value, strength) {
                    return None;
                }
            }
        }
        _ => return None,
    }
    Some(updated)
}

fn update_path(current: &mut Ty, path: &[Expr<'_>], value: &Ty, strength: Strength) -> bool {
    let Some((node, path)) = path.split_last() else {
        *current = if strength == Strength::Possible {
            current.clone().join(value.clone())
        } else {
            value.clone()
        };
        return true;
    };
    if node.field("key").is_some() {
        // A computed store may create a new key. Preserve earlier entries
        // and add the shape this path can introduce, without claiming every
        // other entry now has that field.
        if *current == Undef
            && node
                .field("key")
                .and_then(crate::extension::literal)
                .is_none()
        {
            *current = Hash(Box::new(Never));
        }
        if let Hash(item) = current {
            let mut child = Undef;
            if !update_path(&mut child, path, value, Strength::Definite) {
                return false;
            }
            **item = item.as_ref().clone().join(child);
            return true;
        }
    }
    if let Some(name) = node.field("key").and_then(crate::extension::literal) {
        if *current == Undef {
            *current = Record(Default::default());
        }
        if let Record(fs) = current {
            let field = fs
                .entry(name.into())
                .or_insert((Undef, strength == Strength::Possible));
            field.1 &= strength == Strength::Possible;
            return update_path(&mut field.0, path, value, strength);
        }
    }
    if node.field("index").is_some() && path.is_empty() {
        if *current == Undef {
            *current = value.clone().array();
            return true;
        }
        if let Array(elem) = current {
            **elem = elem.as_ref().clone().join(value.clone());
            return true;
        }
    }
    false
}
