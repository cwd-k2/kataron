//! A mutable sequence is bound before any later expression runs. Read its
//! contents after evaluating the tail and publish only a complete transfer.
use super::*;
use crate::stdlib::{Edit, EditInputs};
mod implicit;

impl Check<'_> {
    pub(super) fn edit_array(
        &mut self,
        site: Expr<'_>,
        args: &[Expr<'_>],
        spec: &Builtin<'_>,
        edit: Edit<'_>,
    ) -> Option<Ty> {
        let EditInputs::Variadic { prefix, .. } = edit.inputs else {
            return Some(self.implicit_edit(site, args.first().copied(), edit));
        };
        let name = spec.name;
        let list = matches!(spec.sig.ret, Context(..));
        let target = args[0];
        let base = aggregate_base(target);
        let (mut original, flexible) = self.array_target(target);
        if original == Never {
            return None;
        }
        let dest = self.destination(base);
        let arguments = crate::ir::is_arguments(target);
        if arguments && self.body.params.open && matches!(original, Tuple(_)) {
            original = Unknown.array()
        }
        let mut indices = Vec::new();
        for (i, &arg) in args[1..].iter().take(prefix).enumerate() {
            let actual = self.scalar(arg);
            if actual == Never {
                return None;
            }
            if !self.numeric_text(arg) {
                self.expect(arg, &Num, &actual, &format!("{name} argument {}", i + 2));
            }
            indices.push(aggregate::decimal_offset(arg.text()));
        }
        let tail = args.get(prefix + 1..).unwrap_or_default();
        let expanded = self.expand_unary_tail(tail);
        let nodes = expanded.as_deref().unwrap_or(tail);
        let mut added = lists::ListBuilder::new();
        let mut guaranteed = 0;
        for &node in nodes {
            let (t, expands) = if flexible && node.kind() == "anonymous_array_expression" {
                (self.capture(node, true), false)
            } else {
                self.list_item(node)
            };
            if t == Never {
                return None;
            }
            guaranteed += if let Tuple(values) = &t {
                values.len()
            } else {
                usize::from(self.single(node))
            };
            if !list
                && !flexible
                && let Array(elem) = &original
            {
                match &t {
                    Tuple(items) => {
                        for item in items {
                            self.check_element(node, elem, item, name)
                        }
                    }
                    Array(item) if expands => self.check_element(node, elem, item, name),
                    _ => self.check_element(node, elem, &t, name),
                }
            }
            let expands = expands
                || nodes.len() == 1 && node.kind().ends_with("_call_expression") && t == Unknown;
            let elem = added.add(t, expands);
            self.array_items.insert(node.id(), elem);
        }
        let added = added.finish();
        let Some(dest) = dest else {
            self.escaped(base, false);
            if list {
                self.out.emit(
                    target.span(),
                    "Unchecked",
                    format!("cannot track {name} destination"),
                );
                return Some(Unknown);
            }
            return Some(spec.sig.ret.clone());
        };
        if list && let Some(Array(t)) = &dest.bound {
            self.check_arg(
                site,
                t,
                &crate::types::reduction::elements(added.clone()),
                &format!("{name} replacement"),
            )
        }
        let current = dest
            .current(&self.env)
            .filter(|_| !arguments || !list)
            .unwrap_or(original);
        if matches!(dest.bound, Some(Tuple(_) | TupleRef(_))) || matches!(current, TupleRef(_)) {
            self.out
                .emit(site.span(), "TypeMismatch", "cannot resize a fixed tuple");
            return Some(if list { Unknown } else { spec.sig.ret.clone() });
        }
        let source = match current {
            t @ (Tuple(_) | Array(_)) => t,
            _ if !list && flexible && !dest.direct() => Never.array(),
            _ if !list => {
                self.resize_array(&self.program.binding(base));
                return Some(spec.sig.ret.clone());
            }
            _ => {
                self.commit_array(dest, Unknown);
                self.out.emit(
                    site.span(),
                    "Unchecked",
                    format!("cannot establish {name} target"),
                );
                return Some(Unknown);
            }
        };
        let change = match edit.apply(source, guaranteed, Some((added, indices))) {
            Ok(change) => change,
            Err(reason) => {
                self.commit_array(dest, Unknown);
                self.out.emit(site.span(), "Unchecked", reason);
                return Some(Unknown);
            }
        };
        self.commit_array(dest, change.after);
        // A scalar reference may have been rebound by a later operand.
        if base.id() == target.id()
            && base.kind() == "array"
            && let Some(slot) = self.env.get_mut(&self.program.binding(base))
            && matches!(slot.current, Array(_))
        {
            slot.require_length(change.minimum);
        }
        if list && change.result.uncertain() {
            self.out.emit(
                site.span(),
                "Unchecked",
                format!("{name} has unknown element types"),
            );
        }
        Some(change.result)
    }
}
