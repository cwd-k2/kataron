//! Check a fresh value against the type of its destination. Reuse the
//! synthesized types of literal children so their effects are counted once.
use super::*;

impl Check<'_> {
    pub(super) fn check_arg(&mut self, n: Expr<'_>, want: &Ty, got: &Ty, context: &str) {
        let n = if n.kind() == "unary_expression" && n.text().starts_with('+') {
            n.first().unwrap_or(n)
        } else {
            n
        };
        let present;
        let want = if matches!(want, Union(_)) && matches!(got, Array(_) | Record(_)) {
            present = want.defined();
            &present
        } else {
            want
        };
        match (n.kind(), want, got) {
            (_, Intersection(members), _) => {
                for member in members {
                    self.check_arg(n, member, got, context)
                }
            }
            (_, Constraint(base, p), _) if want != got => self.refinement(n, base, p, got, context),
            ("parenthesized_expression", Array(elem), Array(actual)) => {
                self.expect(n, elem, actual, context)
            }
            ("anonymous_array_expression", Array(elem), Array(_)) => {
                for item in n.first().map_or_else(Vec::new, Expr::list) {
                    let actual = self
                        .array_items
                        .get(&item.span().start)
                        .cloned()
                        .unwrap_or(Unknown);
                    self.check_arg(item, elem, &actual, context);
                }
            }
            (
                "anonymous_hash_expression" | "parenthesized_expression",
                Hash(_) | Record(_),
                Record(actual),
            ) => {
                let items = n.first().map_or_else(Vec::new, Expr::list);
                let values = items
                    .chunks_exact(2)
                    .map(|kv| (kv[0].text().trim_matches(['\'', '"']), kv[1]))
                    .collect::<BTreeMap<_, _>>();
                if let Hash(elem) = want {
                    for (key, (ty, _)) in actual {
                        self.check_arg(
                            values.get(key.as_str()).copied().unwrap_or(n),
                            elem,
                            ty,
                            context,
                        );
                    }
                } else if let Record(fields) = want {
                    for (key, (ty, optional)) in fields {
                        if let Some((got, _)) = actual.get(key) {
                            self.check_arg(
                                values.get(key.as_str()).copied().unwrap_or(n),
                                ty,
                                got,
                                &format!("{context}.{key}"),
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
            _ => self.expect(n, want, got, context),
        }
    }
}
