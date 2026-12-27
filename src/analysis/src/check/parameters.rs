//! Plain Perl receives an interface through @_. Array reads, forwarding
//! and destructive reads use the same position and length evidence.
use super::*;

// A missing position is different from a supplied undef. Never as the
// repeated element means that no values follow the positional parameters.
pub(super) struct ArgumentRow<'a> {
    pub prefix: &'a [Ty],
    pub rest: &'a Ty,
    pub minimum: usize,
}

impl ArgumentRow<'_> {
    pub fn at(&self, index: usize) -> Ty {
        let value = self.prefix.get(index).unwrap_or(self.rest).clone();
        if index < self.minimum {
            value
        } else {
            value.nullable()
        }
    }

    pub fn elements_from(&self, index: usize) -> Ty {
        self.prefix[index.min(self.prefix.len())..]
            .iter()
            .cloned()
            .fold(self.rest.clone(), Ty::join)
    }
}

impl Slot {
    // The ordinary array bound is sufficient for iteration and remains
    // sound when an alias or join invalidates the fixed positions.
    pub(super) fn set_arguments(&mut self, prefix: &[Ty], rest: &Ty, minimum: usize) {
        if prefix.is_empty() && *rest == Never {
            self.current = Tuple(vec![]);
            return;
        }
        self.current = prefix.iter().cloned().fold(rest.clone(), Ty::join).array();
        self.shape = (!prefix.is_empty()).then(|| {
            std::sync::Arc::new(relations::Shape::Arguments(prefix.to_vec(), rest.clone()))
        });
        self.require_length(minimum);
    }

    // Use only for declared input slots. An untyped body's inferred
    // prefix does not bound the number of arguments accepted at runtime.
    pub(super) fn argument_bounds(&self) -> Option<(usize, usize)> {
        if let Tuple(items) = &self.current {
            return Some((items.len(), items.len()));
        }
        let row = self.argument_row()?;
        let maximum = if row.rest == &Never {
            row.prefix.len()
        } else {
            usize::MAX
        };
        Some((row.minimum, maximum))
    }

    pub(super) fn argument_row(&self) -> Option<ArgumentRow<'_>> {
        match self.shape.as_deref()? {
            relations::Shape::Arguments(prefix, rest) => Some(ArgumentRow {
                prefix,
                rest,
                minimum: self.minimum_length(),
            }),
            _ => None,
        }
    }
}

impl Check<'_> {
    // A list assignment returns its targets in list context. Consult the
    // destination only after evaluation, never by replaying the initializer.
    fn evaluated_array(&self, site: Expr<'_>) -> Option<&Slot> {
        let mut array = crate::ir::ungroup(site);
        if array.kind() == "assignment_expression" && array.get("operator") == "=" {
            let target = array.field("left")?;
            array = target.field("variable").unwrap_or(target);
        }
        if array.kind() != "array" {
            return None;
        }
        self.env.get(&self.program.binding(array))
    }

    pub(super) fn argument_row(&self, site: Expr<'_>) -> Option<ArgumentRow<'_>> {
        self.evaluated_array(site)?.argument_row()
    }

    // A list copy owns its length and slots. Share immutable position
    // evidence until either array is modified, without copying flow guards.
    pub(super) fn copy_positions(&mut self, target: Expr<'_>, source: Expr<'_>) -> bool {
        let Some(slot) = self.evaluated_array(source) else {
            return false;
        };
        let Some(row) = slot.argument_row() else {
            return false;
        };
        let minimum = row.minimum;
        let shape = slot.shape.clone();
        let key = self.program.binding(target);
        if self.binding_bound(&key).is_some() {
            return false;
        }
        let Some(copy) = self.env.get_mut(&key) else {
            return false;
        };
        copy.shape = shape;
        copy.relation = Relation::default();
        copy.require_length(minimum);
        true
    }
}
