//! Contextual inputs belong to the registered closure, never to a local name.
//! Only stage facts here. The normal expression pass evaluates each body once.
use super::{
    catalog::{Callback, Input},
    *,
};

impl Check<'_> {
    pub(in crate::check) fn callback_rows(&mut self, name: &str, array: Expr<'_>) {
        let Some(spec) = self.catalog.callback_table(&self.pkg, name) else {
            return;
        };
        for row in array.list() {
            if row.kind() == "anonymous_array_expression"
                && let Some(cells) = row.first()
            {
                self.stage_inputs(spec, None, &cells.list());
            }
        }
    }
    pub(in crate::check::call) fn listener_inputs(
        &mut self,
        owner: &str,
        name: &str,
        args: &[Expr<'_>],
    ) {
        for class in self.lineage(owner) {
            if let Some(spec) = self.catalog.listener(class, name) {
                self.stage_inputs(spec, Some(owner), args);
                break;
            }
            // A local override need not register the same kind of listener.
            if self.idx.contains_key(&qualify(class, name)) {
                break;
            }
        }
    }
    pub(in crate::check::call) fn uniform_inputs(
        &mut self,
        position: usize,
        class: &str,
        nodes: &[Expr<'_>],
    ) {
        if let Some(node) = callback_at(position, nodes) {
            let inputs = vec![Object(class.into()); index::params(node).len()];
            self.body.callback.inputs.insert(node.span().start, inputs);
        }
    }

    fn stage_inputs(&mut self, spec: &Callback, owner: Option<&str>, nodes: &[Expr<'_>]) {
        let Some(node) = callback_at(spec.position, nodes) else {
            return;
        };
        let inputs = spec
            .inputs
            .iter()
            .map(|param| match param {
                Input::Value(spec) => spec.value(owner, 0, None),
                Input::Code { returns } => Ty::open_code_returning(returns.value(owner, 0, None)),
            })
            .collect();
        self.body.callback.inputs.insert(node.span().start, inputs);
    }
}

fn callback_at<'a>(position: usize, nodes: &[Expr<'a>]) -> Option<Expr<'a>> {
    let &node = nodes.get(position)?;
    // A list expansion before the callback makes its index indeterminate.
    if node.kind() != "anonymous_subroutine_expression"
        || node.header().is_some()
        || !nodes[..position].iter().all(|v| {
            matches!(
                v.without_hashref_plus().kind(),
                "scalar"
                    | "anonymous_subroutine_expression"
                    | "anonymous_array_expression"
                    | "anonymous_hash_expression"
                    | "number"
            ) || crate::extension::literal(*v).is_some()
        })
    {
        return None;
    }
    Some(node)
}
