//! Preserve an input-dependent list segment without changing the meaning
//! of Array (a reference) or executing a producer a second time.
use super::*;
use crate::{
    index::results::{Input, ListResult, Width},
    ir::ungroup,
};

impl Check<'_> {
    /// Syntactic one-value evidence in list context. Even a single call can
    /// emit zero or many values. Do not count it as a scalar by default.
    fn single(&self, n: Expr<'_>) -> bool {
        crate::ir::single_value(n, |v| self.body.values.readers.contains(&v.id()))
    }

    fn original_tail(&self, key: &Binding) -> Option<usize> {
        let (site, start) = self.body.params.tail?;
        let slot = self.env.get(key)?;
        (slot.def.start == site
            && !self.body.flow.stores.contains(&site)
            && !self.body.flow.writes.contains(&site))
        .then_some(start)
    }

    pub(super) fn list_width(&self, rhs: Expr<'_>) -> Option<Width> {
        let mut source = ungroup(rhs);
        while source.kind() == "map_grep_expression" {
            if !self.single(lists::map_result(source)?) {
                return None;
            }
            source = ungroup(source.field("list")?);
        }
        if source.kind() == "conditional_expression" {
            return self.conditional_width(source);
        }
        if !matches!(source.kind(), "array" | "array_deref_expression") {
            return None;
        }
        let base = aggregate_base(source);
        if base.id() == source.id() {
            let key = self.program.binding(source);
            if let Some(start) = self.original_tail(&key) {
                return Some(Width::Remaining(start));
            }
            let slot = self.env.get(&key)?;
            if let Some(relations::Shape::Width(w)) = slot.shape.as_deref() {
                return Some(w.clone());
            }
            return None;
        }
        let mut value = ungroup(base);
        let or_empty = matches!(value.get("operator"), "||" | "//")
            && value
                .field("right")
                .is_some_and(|v| v.kind() == "anonymous_array_expression" && v.first().is_none());
        if or_empty {
            value = ungroup(value.field("left")?);
        }
        Some(Width::Array {
            input: self.width_input(value)?,
            or_empty,
        })
    }

    fn width_input(&self, value: Expr<'_>) -> Option<Input> {
        if value.kind() == "hash_element_expression"
            && let Some(owner) = value.first().filter(|n| n.kind() == "container_variable")
        {
            return Some(Input::Named {
                start: self.original_tail(&self.element_binding(value, owner))?,
                key: crate::extension::literal(value.field("key")?)?.to_owned(),
            });
        }
        if self
            .id_of(value)
            .is_some_and(|id| self.body.flow.writes.contains(&id))
        {
            return None;
        }
        self.input_position(value).map(Input::Positional)
    }

    fn conditional_width(&self, node: Expr<'_>) -> Option<Width> {
        let branch = self.program.instruction(node);
        let [test, left, right] = branch.inputs.as_slice() else {
            return None;
        };
        let condition = ungroup(*test);
        let op = self.program.instruction(condition);
        let (input, defined) = match (op.op, op.inputs.as_slice()) {
            (Op::Builtin("defined"), [value]) => (ungroup(*value), true),
            _ => (condition, false),
        };
        let count = |arm: Expr<'_>| {
            if arm.kind() == "stub_expression" && arm.text() == "()" {
                return Some(0);
            }
            let items = arm.list();
            items.iter().all(|n| self.single(*n)).then_some(items.len())
        };
        Some(Width::Choice {
            input: self.width_input(input)?,
            defined,
            yes: count(*left)?,
            no: count(*right)?,
        })
    }

    pub(super) fn list_result(&self, expr: Expr<'_>, ty: &Ty) -> Option<Box<ListResult>> {
        if !matches!(ty,Context(_,many) if matches!(many.as_ref(),Array(_))) {
            return None;
        }
        let nodes = expr.list();
        if nodes.len() < 2 || nodes.len() > index::infer::LIST_PREFIX {
            return None;
        }
        let mut before = Vec::new();
        let mut after = Vec::new();
        let mut segment = None;
        for node in nodes {
            let item = self.array_items.get(&node.id())?.clone();
            if self.single(node) {
                if segment.is_none() {
                    before.push(item)
                } else {
                    after.push(item)
                }
            } else if segment.is_none() {
                segment = Some((self.list_width(node)?, item));
            } else {
                return None;
            }
        }
        let (width, element) = segment?;
        let result = ListResult {
            before,
            width,
            element,
            after,
        };
        if !Ty::tuple_fits(result.items(1)) {
            return None;
        }
        Some(Box::new(result))
    }

    pub(super) fn instantiate_list(
        &self,
        list: &ListResult,
        args: &[(Expr<'_>, Ty)],
        offset: usize,
    ) -> Option<Ty> {
        // One AST argument is not necessarily one Perl value. In particular
        // an unresolved call can shift every following named argument.
        if args[offset..].iter().any(|(node, ty)| {
            !self.single(*node) && matches!(ty, Unknown | Any | Void | Tuple(_) | Context(..))
        }) {
            return None;
        }
        let count = match &list.width {
            Width::Remaining(i) => args.len().saturating_sub(*i),
            Width::Choice {
                input,
                defined,
                yes,
                no,
            } => {
                let flag = match input.actual(args)? {
                    None => false,
                    Some(site) if site.kind() == "undef_expression" => false,
                    Some(site) if site.kind() == "number" => {
                        *defined || site.text().parse::<i64>().ok()? != 0
                    }
                    Some(site)
                        if matches!(
                            site.kind(),
                            "anonymous_array_expression" | "anonymous_hash_expression"
                        ) =>
                    {
                        true
                    }
                    Some(site) => {
                        let text = crate::source::quoted_literal(site)?;
                        *defined || !matches!(text, "" | "0")
                    }
                };
                if flag { *yes } else { *no }
            }
            Width::Array { input, or_empty } => match input.actual(args)? {
                None if *or_empty => 0,
                Some(site) if *or_empty && site.kind() == "undef_expression" => 0,
                Some(site) if site.kind() == "anonymous_array_expression" => {
                    let items = site.first().map_or_else(Vec::new, Expr::list);
                    if !items.iter().all(|n| self.single(*n)) {
                        return None;
                    }
                    items.len()
                }
                _ => return None,
            },
        };
        if count > 256 || !Ty::tuple_fits(list.items(count)) {
            return None;
        }
        Some(Tuple(list.items(count).cloned().collect()))
    }
}

// An absent argument can select a default. An unknown key or odd tail
// cannot prove absence. A later duplicate literal wins just as in Perl.
impl Input {
    fn actual<'a>(&self, args: &[(Expr<'a>, Ty)]) -> Option<Option<Expr<'a>>> {
        match self {
            Self::Positional(i) => Some(args.get(*i).map(|a| a.0)),
            Self::Named { start, key } => {
                let (pairs, rest) = args.get(*start..)?.as_chunks::<2>();
                if !rest.is_empty() {
                    return None;
                }
                let mut value = None;
                for [k, v] in pairs {
                    if crate::extension::literal(k.0)? == key {
                        value = Some(v.0);
                    }
                }
                Some(value)
            }
        }
    }
}
