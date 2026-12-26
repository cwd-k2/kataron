use super::*;
impl Check<'_> {
    pub(in crate::check) fn edit_string(&mut self, site: Expr<'_>, key: Binding) {
        if let Some(ty) = self.binding_bound(&key).cloned() {
            self.check_arg(site, &ty, &Str, "string mutation");
        }
        self.forget(&key);
        if let Some(slot) = self.env.get_mut(&key) {
            self.body.flow.writes.extend(&slot.origins);
            // A no-match edit can leave its operand untouched.
            slot.current = slot.current.clone().join(Str);
        }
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
                self.write_binding(self.program.binding(base), None, &t, false)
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
        let element = matches!(
            l.kind(),
            "hash_element_expression" | "array_element_expression"
        );
        let target = if element {
            self.element(l, true)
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
            return t;
        }
        self.body.flow.facts.invalidate(l.text());
        if self.env.contains_key(&binding) {
            let next = if let Some(want) = declared {
                self.check_arg(r, &want, &t, "assignment");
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
            self.forget(&binding);
            if operator == "=" {
                self.relate(l, r);
            }
            let slot = self.env.get_mut(&binding).unwrap();
            slot.numeric = numeric;
            if accumulator {
                slot.relation = Relation::Accumulator;
            }
            self.body.flow.stores.insert(slot.def.start);
            slot.current = next;
            self.read(l);
            self.alias(l, r);
        }
        t
    }
    pub(super) fn declare(&mut self, l: Expr<'_>, rhs: Option<Expr<'_>>) -> Ty {
        let Some(var) = l.field("variable") else {
            return self.unpack(l, rhs);
        };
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
            (_, Some(r), Some(TupleRef(_))) if r.kind() == "anonymous_array_expression" => {
                self.capture(r, true)
            }
            (_, Some(r), Some(Fn(sig))) if r.kind() == "anonymous_subroutine_expression" => {
                self.closure(r, &sig.args)
            }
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
                    Array(_) | Record(_) | Open(..) | Hash(_) | Data(..) | Constraint(..)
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
