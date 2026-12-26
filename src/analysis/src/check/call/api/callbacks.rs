//! Contextual inputs belong to the registered closure, never to a local name.
//! Only stage facts here. The normal expression pass evaluates each body once.
use super::{
    catalog::{Callback, Input},
    *,
};

impl Check<'_> {
    pub(in crate::check) fn callback_rows(&mut self, name: &str, array: Expr<'_>) {
        let Some(spec) = API.callback_tables.get(&self.pkg).and_then(|p| p.get(name)) else {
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
        for class in self.hierarchy.lineage(owner) {
            if let Some(spec) = API.listeners.get(class).and_then(|m| m.get(name)) {
                self.stage_inputs(spec, Some(owner), args);
                break;
            }
            // A local override need not register the same kind of listener.
            if self.idx.contains_key(&qualify(class, name)) {
                break;
            }
        }
    }
    fn stage_inputs(&mut self, spec: &Callback, owner: Option<&str>, nodes: &[Expr<'_>]) {
        let Some(node) = nodes.get(spec.position) else {
            return;
        };
        // A list expansion before the callback makes its index indeterminate.
        if node.kind() != "anonymous_subroutine_expression"
            || node.header().is_some()
            || !nodes[..spec.position].iter().all(|v| {
                matches!(
                    v.kind(),
                    "scalar"
                        | "anonymous_subroutine_expression"
                        | "anonymous_array_expression"
                        | "anonymous_hash_expression"
                        | "number"
                ) || crate::extension::literal(*v).is_some()
            })
        {
            return;
        }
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
