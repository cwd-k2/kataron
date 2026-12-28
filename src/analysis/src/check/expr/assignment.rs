use super::*;
impl Check<'_> {
    pub(in crate::check) fn edit_string(&mut self, site: Expr<'_>, key: Binding) {
        self.mutate_slot(site, key, Mutation::Possible(Str), "string mutation");
        self.body.flow.facts = Default::default();
    }
    pub(super) fn assign(&mut self, n: Expr<'_>, l: Expr<'_>, r: Expr<'_>, operator: &str) -> Ty {
        if matches!(
            l.kind(),
            "parenthesized_expression" | "list_expression" | "stub_expression"
        ) {
            return self.unpack(l, Some(r));
        }
        if l.kind() == "slice_expression" {
            return builtins::contexts(Int, self.assign_slice(l, r));
        }
        if l.kind() == "localization_expression" {
            if operator == "="
                && let Some(ty) = self.local_scalars(l, Some(r))
            {
                return ty;
            }
            if let Some(slice) = l.child("slice_expression") {
                return builtins::contexts(Int, self.assign_slice(slice, r));
            }
        }
        if l.kind() == "localization_expression"
            && l.first()
                .is_some_and(|v| matches!(v.kind(), "array" | "hash"))
        {
            return self.sequence(r.list());
        }
        if l.kind() == "variable_declaration" {
            return self.declare(l, Some(r));
        }
        let binding = self.program.binding(l);
        if l.text() == "@_" {
            self.body.params.change_arguments(Arguments::Modified);
        }
        let declared = self
            .env
            .get(&binding)
            .and_then(|slot| self.out.storage.get(&slot.def.start))
            .cloned();
        let mut t = match l.kind() {
            "array" if l.text().starts_with("@$") => self.array_initializer(r, None),
            "array" => self.array_initializer(r, declared.as_ref()),
            "hash" if r.kind() == "parenthesized_expression" => self.record(r.list()),
            "hash" if r.text() != "()" => {
                self.list_value(r);
                Hash(Box::new(Unknown))
            }
            "hash" if r.text() == "()" => declared
                .clone()
                .unwrap_or_else(|| Record(Default::default())),
            _ => self.scalar(r),
        };
        if l.kind() == "scalar_deref_expression" || l.text().starts_with("$$") {
            let target = self.scalar(l);
            self.check_arg(r, &target, &t, "reference assignment");
            self.out.writes.insert(l.span().start, target);
            self.body.flow.facts = Default::default();
            if let Some(base) = l.first().and_then(|x| {
                if x.kind() == "scalar" {
                    Some(x)
                } else {
                    x.first()
                }
            }) {
                self.write_binding(self.program.binding(base), Store::Dereference(&t))
            }
            return t;
        }
        if t == Never {
            return Never;
        }
        if t == Void {
            self.out
                .emit(r.span(), "VoidUse", "cannot store a Void result")
        }
        if matches!(l.kind(), "arraylen" | "arraylen_deref_expression") {
            if self.last_index(l) == Never {
                return Never;
            }
            self.expect(r, &Num, &t, "last index assignment");
            self.write_last_index(l);
            return Int;
        }
        let element = matches!(
            l.kind(),
            "hash_element_expression" | "array_element_expression"
        );
        let target = if element {
            let target = self.element(l, true);
            // A plain replacement of a local record field need not have the
            // old value's type. Compound updates still read that value.
            if operator == "=" && l.kind() == "hash_element_expression"
                && let root = self.aggregate_root(l)
                && self.binding_bound(&root).is_none()
                && self.env.get(&root).is_some_and(|s| matches!(s.current, Record(_))
                    || matches!(&s.current, Union(ts) if ts.iter().all(|t| matches!(t, Record(_)))))
            {
                Unknown
            } else {
                target
            }
        } else {
            // Compound operators need the input type. The occurrence on
            // the left denotes the new value once the store completes.
            self.incoming(&binding)
        };
        if operator != "=" {
            let prior = if element
                && matches!(operator, "+=" | "-=")
                && l.first()
                    .is_some_and(|v| self.binding_bound(&self.element_binding(l, v)).is_none())
                && target.defined() == Num
            {
                Num
            } else if target == Undef
                && matches!(operator, "+=" | "-=" | "*=")
                && self.bound(l).is_none()
                && self.env.contains_key(&binding)
            {
                Int
            } else {
                target.clone()
            };
            t = self.binary(n, operator.trim_end_matches('='), prior, t)
        }
        if element {
            self.body.tests.counters.remove(l.text());
            // Defaults widen the current value of an inferred field.
            // An explicit storage contract still bounds every assignment.
            let defaulting = matches!(operator, "||=" | "//=")
                && l.first().is_some_and(|base| {
                    let key = self.element_binding(l, base);
                    self.env.contains_key(&key) && self.binding_bound(&key).is_none()
                });
            if !defaulting {
                self.check_arg(r, &target, &t, "element assignment");
            }
            self.out.writes.insert(l.span().start, target);
            self.store_element(l, &t);
            if operator == "=" && t.is_reference() {
                self.link_references(l, r);
            }
            return t;
        }
        if self.env.contains_key(&binding) {
            let next = if let Some(want) = declared {
                self.check_arg(r, &want, &t, "assignment");
                // Native fields cannot carry lexical attributes. Both emitters
                // must guard the write itself, using its resolved slot identity.
                if operator == "=" && self.field_sites.contains(&self.env[&binding].def.start) {
                    self.out.writes.insert(l.span().start, want.clone());
                }
                if !t.uncertain()
                    && (want.accepts(&t) != Verdict::Ok
                        || matches!(want, Array(_) | Hash(_) | Record(_) | Open(..)))
                {
                    want
                } else {
                    t.clone()
                }
            } else {
                t.clone()
            };
            let numeric = self.numeric_text(r) && operator == "=";
            let accumulator =
                matches!(operator, "+=" | "-=") && target == Undef && self.bound(l).is_none();
            // Resolve the source before invalidating the destination. They
            // may refer to the same pad, as in $class = ref($class) || $class.
            if operator == "="
                && let Some(identity) = self.instance(r)
            {
                self.remember_instance(r, identity);
            }
            self.rebind(&binding, Some(l.text()), next);
            if operator == "=" {
                self.relate(l, r);
            }
            let slot = self.env.get_mut(&binding).unwrap();
            slot.numeric = numeric;
            if accumulator {
                slot.relation = Relation::Accumulator;
            }

            self.read(l);
            self.alias(l, r);
        } else {
            self.body.flow.facts.invalidate(l.text());
        }
        t
    }
    pub(super) fn declare(&mut self, l: Expr<'_>, rhs: Option<Expr<'_>>) -> Ty {
        if let Some(var) = l.field("variable") {
            return self.declare_slot(l, var, rhs);
        }
        // A bare lexical group allocates independent slots. It consumes
        // no input list, so no array or hash can absorb a later slot.
        if rhs.is_none() && l.text().starts_with("my") && self.annotation(l).is_none() {
            for var in l.children() {
                if matches!(var.kind(), "scalar" | "array" | "hash") {
                    self.declare_slot(l, var, None);
                }
            }
            return Tuple(vec![]);
        }
        self.unpack(l, rhs)
    }

    fn declare_slot(&mut self, l: Expr<'_>, var: Expr<'_>, rhs: Option<Expr<'_>>) -> Ty {
        let annotation = self.annotation(var);
        let mut t = match (var.kind(), rhs, &annotation) {
            ("hash", Some(r), Some(t @ Hash(_))) if r.text() == "()" => t.clone(),
            ("hash", Some(r), _) if r.text() == "()" && l.text().starts_with("our") => {
                Hash(Box::new(Never))
            }
            ("hash", Some(r), _) if r.text() == "()" => Record(Default::default()),
            ("hash", Some(r), _) if r.kind() == "parenthesized_expression" => self.record(r.list()),
            ("hash", Some(r), _) => {
                self.list_value(r);
                Hash(Box::new(Unknown))
            }
            ("array", Some(r), expected) => {
                if expected.is_none() && l.text().split_whitespace().next() == Some("our") {
                    self.callback_rows(var.text(), r);
                }
                self.array_initializer(r, expected.as_ref())
            }
            ("array" | "hash", None, Some(t)) => t.clone(),
            (_, Some(r), Some(bound)) => self
                .contextual_literal(r, bound)
                .unwrap_or_else(|| self.scalar(r)),
            (_, Some(r), _) => self.scalar(r),
            ("array", None, _) if l.text().starts_with("my") => Never.array(),
            ("array", None, _) => Unknown.array(),
            ("hash", None, _) if l.text().starts_with("my") => {
                self.out.hash_writes.insert(var.span().start, Never);
                Hash(Box::new(Never))
            }
            ("hash", None, _) => Hash(Box::new(Unknown)),
            _ => Undef,
        };
        if t == Never {
            return Never;
        }
        if let Some(r) = rhs.filter(|_| t == Void) {
            self.out
                .emit(r.span(), "VoidUse", "cannot store a Void result");
        }
        if let (Some(want), Some(r)) = (&annotation, rhs) {
            self.check_arg(r, want, &t, "initializer");
            // Retain the storage bound for later writes without granting evidence
            // for an initializer whose type is still unknown.
            if !t.uncertain()
                && (matches!(
                    want,
                    Array(_) | Record(_) | Open(..) | Hash(_) | Generic(..) | Constraint(..)
                ) || want.accepts(&t) != Verdict::Ok)
            {
                t = want.clone()
            }
        }
        let numeric = rhs.is_some_and(|r| self.numeric_text(r));
        if annotation.is_none()
            && var.kind() == "scalar"
            && t == Unknown
            && let Some(mut path) = rhs.and_then(|r| self.projection(r))
        {
            path.scalar = true;
            self.remember_projection(var, path);
        }
        self.define(var, annotation, t.clone());
        if var.kind() == "scalar"
            && let Some(i) = rhs.and_then(|v| self.body.direct_input(v))
        {
            self.body
                .params
                .positions
                .entry(var.span().start)
                .or_insert(i);
        }
        if numeric {
            self.env
                .get_mut(&self.program.binding(var))
                .unwrap()
                .numeric = true;
        }
        if let Some(rhs) = rhs {
            self.relate(var, rhs);
            if let Some(i) = self.body.params.positions.get(&var.span().start)
                && let Some(name) = self.body.params.classes.get(*i).filter(|s| !s.is_empty())
                && let Some(slot) = self.env.get_mut(&self.program.binding(var))
            {
                slot.shape = Some(std::sync::Arc::new(relations::Shape::Instance(
                    index::Instance::Fixed(name.clone()),
                )));
            }
            self.describe_instance(var);
            self.alias(var, rhs)
        }
        t
    }
}
