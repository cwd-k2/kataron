//! Normalize prefix, braced and postfix array dereferences. Read the
//! operand in scalar context. Mutations need the underlying lvalue.
use super::*;

fn matches_array_or_empty(t: &Ty) -> bool {
    matches!(t, Undef)
        || matches!(t, Union(arms)
        if arms.iter().all(|v| matches!(v, Undef | Array(_) | TupleRef(_))))
}

impl Check<'_> {
    // $#xs is the last index, not the count. Indirect forms evaluate
    // their operand once, even when only the integer result is needed.
    pub(super) fn last_index(&mut self, n: Expr<'_>) -> Ty {
        let base = aggregate_base(n);
        if base.id() != n.id() {
            let t = self.scalar(base);
            let nested = matches!(
                base.kind(),
                "hash_element_expression" | "array_element_expression"
            );
            let key = if nested {
                self.aggregate_root(base)
            } else {
                self.program.binding(base)
            };
            let writable = (nested || base.kind() == "scalar")
                && self.env.contains_key(&key)
                && self.binding_bound(&key).is_none();
            match t {
                Never => return Never,
                _ if writable && t.defined() != t && matches_array_or_empty(&t) => {
                    // A writable missing position acquires a new empty
                    // array. Existing references keep their element type.
                    let value = t.defined().join(Never.array());
                    if nested {
                        self.store_element(base, &value);
                    } else {
                        self.mutate_slot(
                            base,
                            key,
                            Mutation::Replace(value),
                            "array autovivification",
                        );
                    }
                }
                Array(_) | TupleRef(_) => (),
                Union(ref arms) if arms.iter().all(|v| matches!(v, Array(_) | TupleRef(_))) => (),
                Object(_) | Generic(..) | Unknown | Any => {
                    self.out.emit(
                        n.span(),
                        "Unchecked",
                        "cannot establish array reference for last index",
                    );
                }
                _ => self.expect(base, &Unknown.array(), &t, "last index"),
            }
        }
        Int
    }

    pub(super) fn last_index_binding(&self, n: Expr<'_>) -> Option<Binding> {
        if !matches!(n.kind(), "arraylen" | "arraylen_deref_expression") {
            return None;
        }
        let base = aggregate_base(n);
        if base.id() == n.id() {
            let name = n.child("varname")?.text();
            let name = name.strip_prefix("\\@").unwrap_or(name);
            return Some(Binding::Named(format!("@{name}")));
        }
        (base.kind() == "scalar").then(|| self.program.binding(base))
    }

    pub(super) fn write_last_index(&mut self, n: Expr<'_>) {
        self.observe(n, "array resize", &Effects::label("State"));
        self.body.flow.facts = Default::default();
        let Some(key) = self
            .last_index_binding(n)
            .filter(|key| self.env.contains_key(key))
        else {
            self.out
                .emit(n.span(), "Unchecked", "cannot establish resized array");
            return;
        };
        if let Some(bound) = self.binding_bound(&key) {
            match bound {
                Tuple(_) | TupleRef(_) => {
                    self.out
                        .emit(n.span(), "TypeMismatch", "cannot resize a fixed tuple")
                }
                Array(t) if t.as_ref().clone().nullable() != **t => self.out.emit(
                    n.span(),
                    "Unchecked",
                    "resizing may introduce undefined elements",
                ),
                _ => (),
            }
        }
        let ids = self.env[&key].origins.clone();
        self.resize_array(&key);
        // Growth leaves holes. Even a truncation loses the old positions.
        for (_, slot) in self
            .env
            .iter_mut()
            .filter(|(k, s)| **k == key || !s.origins.is_disjoint(&ids))
        {
            slot.current = match &slot.current {
                Tuple(xs) | TupleRef(xs) => xs.iter().cloned().fold(Undef, Ty::join).array(),
                Array(t) => t.as_ref().clone().nullable().array(),
                _ => Unknown,
            };
        }
    }

    pub(super) fn array_type(&mut self, n: Expr<'_>) -> Ty {
        let base = aggregate_base(n);
        if base.id() == n.id() {
            // The binding already determines list context. Project each
            // reaching array before treating its value as a reference.
            return match self.read(n) {
                Union(arms) if arms.iter().all(|v| matches!(v, Array(_) | Tuple(_))) => {
                    arms.into_iter().fold(Never, lists::join_rows)
                }
                value => value,
            };
        }
        let ty = self.scalar(base);
        if matches!(ty, Object(_)) {
            // A class can bless an array or overload array dereferencing.
            return Unknown;
        }
        // A choice of references expands each alternative before joining.
        if let Union(arms) = &ty
            && arms.iter().all(|a| matches!(a, Array(_) | TupleRef(_)))
        {
            return arms
                .iter()
                .cloned()
                .map(|a| match a {
                    Array(t) => *t,
                    TupleRef(v) => v.into_iter().fold(Never, Ty::join),
                    _ => unreachable!(),
                })
                .fold(Never, Ty::join)
                .array();
        }
        ty
    }
    pub(super) fn array_target(&mut self, n: Expr<'_>) -> (Ty, bool) {
        let base = aggregate_base(n);
        let mut root = base;
        let mut binding = self.program.binding(root);
        while matches!(
            root.kind(),
            "hash_element_expression" | "array_element_expression"
        ) {
            let Some(parent) = root.first() else { break };
            binding = self.element_binding(root, parent);
            root = parent;
        }
        let flexible = self.binding_bound(&binding).is_none() && self.env.contains_key(&binding);
        let ty = if matches!(
            base.kind(),
            "hash_element_expression" | "array_element_expression"
        ) {
            self.element(base, true)
        } else {
            self.array_type(n)
        };
        (ty, flexible)
    }
    pub(super) fn resize_array(&mut self, key: &Binding) {
        // Resizing through an alias invalidates all previous size proofs.
        if let Some(slot) = self.env.get(key) {
            let ids = slot.origins.clone();
            self.body.flow.writes.extend(&ids);
            for other in self
                .env
                .values_mut()
                .filter(|s| !s.origins.is_disjoint(&ids))
            {
                other.relation = Relation::None;
                if matches!(
                    other.shape.as_deref(),
                    Some(relations::Shape::List(_) | relations::Shape::Arguments(..))
                ) {
                    other.shape = None;
                }
            }
        }
        self.forget(key);
    }
}
