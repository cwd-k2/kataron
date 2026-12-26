//! Check a fresh value against the type of its destination. Reuse the
//! synthesized types of literal children so their effects are counted once.
use super::*;

// A map callback has already restored its lexical bindings and topic.
// Reuse its cached values, without imposing constraints in the outer scope.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Current,
    Mapped,
}

impl Check<'_> {
    pub(super) fn check_arg(&mut self, n: Expr<'_>, want: &Ty, got: &Ty, context: &str) {
        self.check_value(n, want, got, context, Scope::Current)
    }

    pub(super) fn check_element(&mut self, n: Expr<'_>, want: &Ty, got: &Ty, context: &str) {
        self.check_list_item(n, want, got, context, Scope::Current)
    }

    fn check_list_item(&mut self, n: Expr<'_>, want: &Ty, got: &Ty, context: &str, scope: Scope) {
        if *got != Never
            && let Some(outputs) = lists::map_outputs(n)
            && !outputs.is_empty()
            && outputs
                .iter()
                .all(|item| self.array_items.contains_key(&item.id()))
        {
            for item in outputs {
                let ty = self.array_items[&item.id()].clone();
                self.check_list_item(item, want, &ty, context, Scope::Mapped);
            }
        } else {
            self.check_value(n, want, got, context, scope)
        }
    }

    fn check_value(&mut self, n: Expr<'_>, want: &Ty, got: &Ty, context: &str, scope: Scope) {
        let n = if n.kind() == "unary_expression" && n.text().starts_with('+') {
            n.first().unwrap_or(n)
        } else {
            n
        };
        // A fresh aggregate can be initialized element by element when
        // exactly one arm has its shape. Keep ambiguous unions intact.
        let want = match (want, got) {
            (Union(arms), Array(_) | Record(_)) => {
                let mut candidates = arms.iter().filter(|arm| {
                    arm.reference_kind().is_none() || arm.reference_kind() == got.reference_kind()
                });
                match (candidates.next(), candidates.next()) {
                    (Some(only), None) => only,
                    _ => want,
                }
            }
            _ => want,
        };
        if let (Object(expected), Object(actual)) = (want, got)
            && self.hierarchy.lineage(actual).any(|c| c == expected)
        {
            return;
        }
        if scope == Scope::Current
            && let Object(expected) = want
            && self.has_dispatch_class(n, expected)
        {
            return;
        }
        match (n.kind(), want, got) {
            (_, Intersection(members), _) => {
                for member in members {
                    self.check_value(n, member, got, context, scope)
                }
            }
            (_, Constraint(base, p), _) if scope == Scope::Current && want != got => {
                self.refinement(n, base, p, got, context)
            }
            ("parenthesized_expression", Array(elem), Array(actual)) => {
                self.expect(n, elem, actual, context)
            }
            ("anonymous_array_expression", TupleRef(expected), TupleRef(actual))
                if expected.len() == actual.len()
                    && n.first().is_some_and(|x| x.list().len() == actual.len()) =>
            {
                for ((item, want), got) in n
                    .first()
                    .unwrap()
                    .list()
                    .into_iter()
                    .zip(expected)
                    .zip(actual)
                {
                    self.check_value(item, want, got, context, scope)
                }
            }
            ("anonymous_array_expression", Array(elem), Array(_)) => {
                for item in n.first().map_or_else(Vec::new, Expr::list) {
                    let actual = self.array_items.get(&item.id()).cloned().unwrap_or(Unknown);
                    self.check_list_item(item, elem, &actual, context, scope);
                }
            }
            (
                "anonymous_hash_expression" | "parenthesized_expression",
                Hash(_) | Record(_),
                Record(actual),
            ) => {
                let items = n.first().map_or_else(Vec::new, Expr::list);
                let values = items
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|kv| (kv[0].text().trim_matches(['\'', '"']), kv[1]))
                    .collect::<BTreeMap<_, _>>();
                if let Hash(elem) = want {
                    for (key, (ty, _)) in actual {
                        self.check_value(
                            values.get(key.as_str()).copied().unwrap_or(n),
                            elem,
                            ty,
                            context,
                            scope,
                        );
                    }
                } else if let Record(fields) = want {
                    for (key, (ty, optional)) in fields {
                        if let Some((got, _)) = actual.get(key) {
                            self.check_value(
                                values.get(key.as_str()).copied().unwrap_or(n),
                                ty,
                                got,
                                &format!("{context}.{key}"),
                                scope,
                            );
                        } else if !optional {
                            self.out.emit(
                                n.span(),
                                "MissingField",
                                format!("{context}: missing {key}"),
                            );
                        }
                    }
                }
            }
            _ if scope == Scope::Mapped => self.compare_value(n, want, got, context),
            _ => self.expect(n, want, got, context),
        }
    }
}
