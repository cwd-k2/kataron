//! A bounded summary of a leaf calculation on a record. The entire body
//! must be accounted for: neither a Pure annotation nor the absence of a
//! recorded store rules out returning the reference or passing it elsewhere.
use super::*;
use crate::ir::{ParameterSetup, value_site};
use index::results::{FieldGuard, FieldKey, FieldRead, FieldTest, LIMIT, RecordReads};

mod guards;

#[derive(Clone)]
enum Source {
    Input(usize),
    Field(usize, FieldRead),
}

struct Sources<'a> {
    program: &'a Program<'a>,
    bindings: BTreeMap<Binding, Source>,
    direct: bool,
}

impl Sources<'_> {
    fn resolve(&self, site: Expr<'_>) -> Option<Source> {
        let site = value_site(site);
        if site.kind() == "scalar" {
            return self.bindings.get(&self.program.binding(site)).cloned();
        }
        if self.direct {
            return site.argument_index().filter(|i| *i < 64).map(Source::Input);
        }
        None
    }

    fn load(&self, site: Expr<'_>) -> Option<Source> {
        let site = value_site(site);
        let (field, fallback) = if site.get("operator") == "//" {
            let default = site.field("right")?;
            if default.kind() != "number" {
                return None;
            }
            (
                value_site(site.field("left")?),
                Some(expr::numeric::literal(default.text())),
            )
        } else {
            (site, None)
        };
        if field.kind() == "hash_element_expression" {
            let Source::Input(i) = self.resolve(field.first()?)? else {
                return None;
            };
            let key = field.field("key")?;
            let key = if let Some(name) = crate::extension::literal(key) {
                FieldKey::Literal(name.into())
            } else if let Source::Input(j) = self.resolve(key)? {
                FieldKey::Input(j)
            } else {
                return None;
            };
            return Some(Source::Field(i, FieldRead { key, fallback }));
        }
        match (self.resolve(field)?, fallback) {
            (source, None) => Some(source),
            (Source::Field(i, mut read), default) if read.fallback.is_none() => {
                read.fallback = default;
                Some(Source::Field(i, read))
            }
            _ => None,
        }
    }
}

impl Check<'_> {
    pub(super) fn record_reads(
        &self,
        sub: Expr<'_>,
        block: Expr<'_>,
        params: &[Expr<'_>],
    ) -> Option<RecordReads> {
        if sub.native_method() || self.body.recursive {
            return None;
        }
        let body = self.program.instruction(block);
        if body.inputs.len() > 2 * LIMIT || params.len() > 2 * LIMIT {
            return None;
        }
        let setup = ParameterSetup::read(sub);
        let signature = sub.child("signature").is_some();
        let mut bindings = BTreeMap::new();
        if signature {
            for (i, param) in params.iter().enumerate() {
                if param.field("default").is_some() {
                    return None;
                }
                bindings.insert(
                    self.program.binding(param.child("scalar")?),
                    Source::Input(i),
                );
            }
        } else {
            for (i, var) in setup.vars.iter().enumerate() {
                bindings.insert(self.program.binding(*var), Source::Input(i));
            }
        }
        let skip = if signature { 0 } else { setup.statements };
        let (last, copies) = body.inputs.get(skip..)?.split_last()?;
        let mut sources = Sources {
            program: self.program,
            bindings,
            direct: !signature && skip == 0,
        };
        let mut guards = vec![];
        let mut input = None;
        // A copy observes the binding before shadowing. A conditional
        // return contributes only its surviving edge to the next statement.
        for stmt in copies {
            let inst = self.program.instruction(*stmt);
            if let (
                Op::Branch {
                    inverted,
                    statement,
                },
                [cond, exit],
            ) = (inst.op, inst.inputs.as_slice())
            {
                let exit = sources.return_value(*exit, statement)?;
                guards.push(sources.guard(*cond, inverted, exit, &mut input)?);
                continue;
            }
            let (Op::Assign("="), [lhs, rhs]) = (inst.op, inst.inputs.as_slice()) else {
                return None;
            };
            if lhs.kind() != "variable_declaration" || !lhs.text().starts_with("my ") {
                return None;
            }
            let [var] = *lhs.children().as_slice() else {
                return None;
            };
            let source = sources.load(*rhs)?;
            if var.kind() != "scalar" || self.out.storage.contains_key(&var.span().start) {
                return None;
            }
            sources.bindings.insert(self.program.binding(var), source);
        }
        let tail = self.program.instruction(*last);
        let root = match (tail.op, tail.inputs.as_slice()) {
            (Op::Return, [value]) => *value,
            _ => *last,
        };
        let root = sources.split_tail(root, &mut input, &mut guards)?;
        let mut pending = vec![root];
        let mut fields = vec![];
        let mut arithmetic = false;
        let mut integral = true;
        let mut budget = 2 * LIMIT;
        while let Some(term) = pending.pop() {
            budget = budget.checked_sub(1)?;
            let term = value_site(term);
            let inst = self.program.instruction(term);
            match (inst.op, inst.inputs.as_slice()) {
                (Op::Binary(op @ ("+" | "-" | "*" | "%" | "/" | "**")), [a, b]) => {
                    arithmetic = true;
                    integral &= !matches!(op, "/" | "**");
                    pending.extend([*b, *a]);
                    continue;
                }
                (Op::Number(n), _) => {
                    integral &= expr::numeric::literal(n) == Int;
                    continue;
                }
                _ => {}
            }
            let Source::Field(i, read) = sources.load(term)? else {
                return None;
            };
            if *input.get_or_insert(i) != i {
                return None;
            }
            if !fields.contains(&read) {
                fields.push(read);
            }
        }
        Some(RecordReads {
            guards,
            input: input?,
            fields,
            arithmetic,
            integral,
        })
    }

    // The record type alone cannot prove the absence of extra keys. Keep the
    // literal's complete key set and numeric string evidence only while fresh.
    pub(super) fn literal_fields(&self, n: Expr<'_>) -> Option<BTreeMap<String, bool>> {
        let n = value_site(n);
        if n.kind() != "anonymous_hash_expression" {
            return None;
        }
        let items = n.first().map_or_else(Vec::new, Expr::list);
        let (pairs, rest) = items.as_chunks::<2>();
        if !rest.is_empty() || pairs.len() > 64 {
            return None;
        }
        let mut fields = BTreeMap::new();
        for [k, v] in pairs {
            if lists::spread_node(*v) || v.kind() == "hash" {
                return None;
            }
            let key = crate::extension::literal(*k)?;
            let numeric = self.numeric_text(*v);
            fields.insert(key.to_owned(), numeric);
        }
        Some(fields)
    }
}
