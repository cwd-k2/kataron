//! Preserve input-dependent list segments without changing the meaning
//! of Array (a reference) or executing a producer a second time.
use super::*;
use crate::{
    index::results::{Arm, Input, ListResult, ListShape, Segment},
    ir::ungroup,
};

impl Check<'_> {
    /// Syntactic one-value evidence in list context. Even a single call can
    /// emit zero or many values. Do not count it as a scalar by default.
    pub(super) fn single(&self, n: Expr<'_>) -> bool {
        crate::ir::single_value(n, |v| self.body.values.single_results.contains(&v.id()))
    }

    fn original_tail(&self, key: &Binding) -> Option<usize> {
        let (site, start) = self.body.params.tail?;
        let slot = self.env.get(key)?;
        (slot.def.start == site
            && !self.body.flow.stores.contains(&site)
            && !self.body.flow.writes.contains(&site))
        .then_some(start)
    }

    pub(super) fn list_shape(&self, rhs: Expr<'_>) -> Option<ListShape> {
        let mut source = ungroup(rhs);
        while matches!(
            crate::stdlib::environment::iteration(source),
            Some(crate::stdlib::environment::Iteration::Topic { .. })
        ) {
            if !self.single(lists::map_result(source)?) {
                return None;
            }
            source = ungroup(source.field("list")?);
        }
        let mut shape = self.source_shape(source)?;
        if source.id() != ungroup(rhs).id()
            && let ListShape::Choice { yes, no, .. } = &mut shape
        {
            // map has one result per input, but can change each value.
            *yes = Arm::Count(yes.len());
            *no = Arm::Count(no.len());
        }
        Some(shape)
    }

    fn source_shape(&self, source: Expr<'_>) -> Option<ListShape> {
        if source.kind() == "conditional_expression" {
            return self.conditional_shape(source);
        }
        if !matches!(source.kind(), "array" | "array_deref_expression") {
            return None;
        }
        let base = aggregate_base(source);
        if base.id() == source.id() {
            let key = self.program.binding(source);
            if let Some(start) = self.original_tail(&key) {
                return Some(ListShape::Remaining(start));
            }
            let slot = self.env.get(&key)?;
            if let Some(relations::Shape::List(w)) = slot.shape.as_deref() {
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
        Some(ListShape::Array {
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

    fn conditional_shape(&self, node: Expr<'_>) -> Option<ListShape> {
        let branch = self.program.instruction(node);
        let [test, left, right] = branch.inputs.as_slice() else {
            return None;
        };
        let condition = ungroup(*test);
        let op = self.program.instruction(condition);
        let (input, defined) = match (op.op.evaluation(), op.inputs.as_slice()) {
            (Some(crate::stdlib::Evaluation::Probe { defined: true }), [value]) => {
                (ungroup(*value), true)
            }
            _ => (condition, false),
        };
        let arm_shape = |arm: Expr<'_>| {
            if arm.kind() == "stub_expression" && arm.text() == "()" {
                return Some(Arm::Count(0));
            }
            let items = arm.list();
            if !items.iter().all(|n| self.single(*n)) {
                return None;
            }
            // sequence_value recorded the two arms before the branch join.
            if items.len() <= index::infer::LIST_PREFIX
                && let Some(slots) = items
                    .iter()
                    .map(|v| self.array_items.get(&v.id()))
                    .collect::<Option<Vec<_>>>()
                && Ty::tuple_fits(slots.iter().copied())
            {
                return Some(Arm::Values(slots.into_iter().cloned().collect()));
            }
            Some(Arm::Count(items.len()))
        };
        Some(ListShape::Choice {
            input: self.width_input(input)?,
            defined,
            yes: arm_shape(*left)?,
            no: arm_shape(*right)?,
        })
    }

    pub(super) fn list_result(&self, expr: Expr<'_>, ty: &Ty) -> Option<ListResult> {
        if !self.body.flow.loop_exits.is_empty() || !self.body.flow.callback_stores.is_empty() {
            return None;
        }
        let Context(_, many) = ty else { return None };
        let Array(bound) = many.as_ref() else {
            return None;
        };
        let nodes = expr.list();
        if nodes.is_empty() || nodes.len() > index::infer::LIST_PREFIX {
            return None;
        }
        let single = nodes.len() == 1;
        let mut parts = Vec::with_capacity(nodes.len());
        for node in nodes {
            let item = if single {
                bound.as_ref()
            } else {
                self.array_items.get(&node.id())?
            };
            parts.push(if self.single(node) {
                Segment::Value(item.clone())
            } else if node.kind() == "array"
                && aggregate_base(node).id() == node.id()
                && let Some(start) = self.original_tail(&self.program.binding(node))
            {
                Segment::Tail(start)
            } else {
                Segment::Spread(self.list_shape(node)?, item.clone())
            });
        }
        if parts.iter().all(|s| matches!(s, Segment::Value(_)))
            || !Ty::tuple_fits(parts.iter().filter_map(|s| match s {
                Segment::Value(t) | Segment::Spread(_, t) => Some(t),
                Segment::Tail(_) => None,
            }))
        {
            return None;
        }
        Some(ListResult(parts.into()))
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
        // Bound the entire expansion before cloning any element types.
        // A tail can occur more than once in the same list.
        const LIMIT: usize = 256;
        let mut items = Vec::new();
        for part in list.0.iter() {
            let remaining = LIMIT - items.len();
            match part {
                Segment::Value(t) if remaining > 0 => items.push(t),
                Segment::Value(_) => return None,
                Segment::Tail(i) => {
                    let tail = args.get(*i..).unwrap_or_default();
                    if tail.len() > remaining {
                        return None;
                    }
                    items.extend(tail.iter().map(|(_, t)| t));
                }
                Segment::Spread(width, t) => {
                    let arm = self.select_arm(width, args)?;
                    if arm.len() > remaining {
                        return None;
                    }
                    match arm {
                        Arm::Count(count) => items.extend(std::iter::repeat_n(t, count)),
                        Arm::Values(xs) => items.extend(xs.iter()),
                    }
                }
            }
        }
        Ty::tuple_fits(items.iter().copied()).then(|| Tuple(items.into_iter().cloned().collect()))
    }

    fn select_arm<'a>(
        &self,
        width: &'a ListShape,
        args: &[(Expr<'_>, Ty)],
    ) -> Option<Arm<&'a [Ty]>> {
        let count = match width {
            ListShape::Remaining(i) => args.len().saturating_sub(*i),
            ListShape::Choice {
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
                            site.without_hashref_plus().kind(),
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
                match if flag { yes } else { no } {
                    Arm::Count(n) => *n,
                    Arm::Values(xs) => return Some(Arm::Values(xs)),
                }
            }
            ListShape::Array { input, or_empty } => match input.actual(args)? {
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
        Some(Arm::Count(count))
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
