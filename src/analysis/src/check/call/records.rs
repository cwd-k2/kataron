//! Apply a verified record read at this call only. No changes to the
//! caller's storage type, generic binding, or normal mutable subtyping.
use super::*;
use crate::check::flow::records::FieldState;
use index::results::FieldKey;

impl FieldKey {
    fn resolve<'s>(
        &'s self,
        args: &[(Expr<'s>, Ty)],
        check: &Check<'_>,
    ) -> Option<std::borrow::Cow<'s, str>> {
        match self {
            Self::Literal(name) => Some(name.as_str().into()),
            Self::Input(j) => {
                let arg = args.get(*j)?.0;
                if arg.kind() == "scalar" {
                    let slot = check.env.get(&check.program.binding(arg))?;
                    if let Some(relations::Shape::Text(key)) = slot.shape.as_deref() {
                        return Some(key.clone().into());
                    }
                }
                crate::extension::literal(arg).map(Into::into)
            }
        }
    }
}

impl Check<'_> {
    pub(super) fn read_position(
        &self,
        call: Call<'_, '_>,
        plan: &Resolution<'_>,
        args: &[(Expr<'_>, Ty)],
    ) -> Option<usize> {
        if call.kind != Kind::Function || plan.recursive || !plan.mutates.is_empty() {
            return None;
        }
        let reads = plan.demands?.record.as_ref()?;
        // A runtime-selected field does not justify changing how an
        // annotated record parameter is checked.
        if plan.annotated
            && reads
                .fields
                .iter()
                .map(|r| &r.key)
                .chain(reads.guards.iter().map(|g| &g.key))
                .any(|k| matches!(k, FieldKey::Input(_)))
        {
            return None;
        }
        let i = reads.input;
        // Plain lexical key arguments after the record are also stable.
        // Do not look past calls, stores or argument expansions.
        let last = args
            .iter()
            .enumerate()
            .skip(i + 1)
            .take_while(|(_, (node, _))| node.kind() == "scalar")
            .map(|(j, _)| j)
            .last()
            .unwrap_or(i);
        arguments::stable_argument(call, args, last).map(|_| i)
    }

    pub(super) fn specialize_record(
        &mut self,
        call: Call<'_, '_>,
        plan: &mut Resolution<'_>,
        args: &[(Expr<'_>, Ty)],
    ) {
        if plan.annotated {
            return;
        }
        let Some(i) = self.read_position(call, plan, args) else {
            return;
        };
        let (Some(reads), Target::Checked(target), (site, Record(fields) | Open(fields, _))) = (
            plan.demands.and_then(|d| d.record.as_deref()),
            &mut plan.target,
            &args[i],
        ) else {
            return;
        };
        let literal = self.literal_fields(*site);
        let shape = self
            .env
            .get(&self.program.binding(*site))
            .and_then(|s| s.shape.clone());
        let keys = literal.as_ref().or_else(|| match shape.as_deref()? {
            relations::Shape::RecordLiteral(keys) => Some(keys),
            _ => None,
        });
        let numeric =
            target.sig.ret == Num || (!reads.guards.is_empty() && target.sig.ret == Num.nullable());
        if (reads.arithmetic && !numeric) || (!reads.arithmetic && target.sig.ret != Unknown) {
            return;
        }

        let initial = |key: &str| match fields.get(key) {
            Some((ty, optional)) => Some(FieldState {
                absent: *optional,
                present: ty.clone(),
            }),
            None if keys.is_some_and(|keys| !keys.contains_key(key)) => Some(FieldState {
                absent: true,
                present: Never,
            }),
            None => None,
        };
        let mut facts = BTreeMap::new();
        let mut exits = Never;
        for guard in &reads.guards {
            let Some(key) = guard.key.resolve(args, self) else {
                return;
            };
            let Some(state) = facts.remove(key.as_ref()).or_else(|| initial(&key)) else {
                return;
            };
            let (yes, no) = state.split(guard.test);
            let (next, exit) = if guard.continues_if {
                (yes, no)
            } else {
                (no, yes)
            };
            if exit.possible() {
                exits = exits.join(guard.exit.clone());
            }
            if !next.possible() {
                target.sig.ret = exits;
                return;
            }
            facts.insert(key, next);
        }

        let mut integral = reads.integral;
        for read in &reads.fields {
            let Some(key) = read.key.resolve(args, self) else {
                integral = false;
                continue;
            };
            let key = key.as_ref();
            let Some(state) = facts.get(key).cloned().or_else(|| initial(key)) else {
                integral = false;
                continue;
            };
            let missing = state.present == Never;
            let ty = state.value();
            let value = match &read.fallback {
                Some(default) => {
                    crate::stdlib::policy::binary("//", ty, default.clone(), &self.given)
                }
                None => ty,
            };
            if !reads.arithmetic {
                // Ordinary projections already have a path in specialize_result.
                // Join only reachable exits with the surviving field.
                if read.fallback.is_some() || !reads.guards.is_empty() {
                    let result = exits.join(value);
                    if result.within_budget() {
                        target.sig.ret = result;
                    }
                }
                return;
            }
            if value == Int {
                continue;
            }
            integral = false;
            if value == Undef && missing {
                self.out.emit(
                    site.span(),
                    "MissingField",
                    format!(
                        "argument {} of {}: missing {key} for arithmetic",
                        i + 1,
                        call.name
                    ),
                );
            } else if value != Bool && keys.is_none_or(|keys| keys.get(key) != Some(&true)) {
                self.compare_value(
                    *site,
                    &Num,
                    &value,
                    &format!("argument {} of {}.{key} in arithmetic", i + 1, call.name),
                );
            }
        }
        if reads.arithmetic {
            target.sig.ret = exits.join(if integral { Int } else { Num });
        }
    }

    // This is a one-way check on a proven read. An omitted key is safe
    // only when the absent key isn't merely hidden by a narrower view.
    pub(super) fn readable(&self, site: Expr<'_>, actual: &Ty, expected: &Ty) -> bool {
        let (Record(actual), Record(expected)) = (actual, expected) else {
            return false;
        };
        if site.kind() != "scalar" {
            return false;
        }
        let known = self
            .env
            .get(&self.program.binding(site))
            .and_then(|s| s.shape.as_deref());
        expected.iter().all(|(key, (ty, optional))| {
            let Some((got, absent)) = actual.get(key) else {
                return *optional && matches!(known, Some(relations::Shape::RecordLiteral(keys)) if !keys.contains_key(key));
            };
            (!absent || *optional)
                && crate::subtype::check(got, ty, &self.given, None) == Verdict::Ok
        })
    }
}
