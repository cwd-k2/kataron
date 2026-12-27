//! Apply a verified record read at this call only. No changes to the
//! caller's storage type, generic binding, or normal mutable subtyping.
use super::*;
use index::results::FieldKey;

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
                .any(|r| matches!(r.key, FieldKey::Input(_)))
        {
            return None;
        }
        let i = reads.input;
        arguments::stable_argument(call, args, i).map(|_| i)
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
        let (Some(reads), Target::Checked(target), (site, Record(fields))) = (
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
        if (reads.arithmetic && target.sig.ret != Num)
            || (!reads.arithmetic && target.sig.ret != Unknown)
        {
            return;
        }
        let mut integral = reads.integral;
        for read in &reads.fields {
            let key = match &read.key {
                FieldKey::Literal(name) => name.as_str(),
                FieldKey::Input(j) => {
                    let Some(name) = args
                        .get(*j)
                        .and_then(|(arg, _)| crate::extension::literal(*arg))
                    else {
                        integral = false;
                        continue;
                    };
                    name
                }
            };
            let ty = match fields.get(key) {
                Some((ty, true)) => ty.clone().nullable(),
                Some((ty, false)) => ty.clone(),
                None if keys.is_some_and(|keys| !keys.contains_key(key)) => Undef,
                None => {
                    integral = false;
                    continue;
                }
            };
            let value = match &read.fallback {
                Some(default) => rules::binary("//", ty, default.clone(), &self.given),
                None => ty,
            };
            if !reads.arithmetic {
                // A plain field projection is handled by specialize_result.
                if read.fallback.is_some() && value.within_budget() {
                    target.sig.ret = value;
                }
                return;
            }
            if value == Int {
                continue;
            }
            integral = false;
            if value == Undef && !fields.contains_key(key) {
                self.out.emit(
                    site.span(),
                    "MissingField",
                    format!(
                        "argument {} of {}: missing {key} for arithmetic",
                        i + 1,
                        call.name
                    ),
                );
            } else if value != Bool && !keys.is_some_and(|keys| keys.get(key) == Some(&true)) {
                self.compare_value(
                    *site,
                    &Num,
                    &value,
                    &format!("argument {} of {}.{key} in arithmetic", i + 1, call.name),
                );
            }
        }
        if reads.arithmetic && integral {
            target.sig.ret = Int;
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
