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
    pub(super) fn argument_row(&self, site: Expr<'_>) -> Option<ArgumentRow<'_>> {
        if !crate::ir::is_arguments(site) {
            return None;
        }
        self.env.get(&Binding::Named("@_".into()))?.argument_row()
    }
}
