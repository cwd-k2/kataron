//! Normalize prefix, braced and postfix array dereferences. Read the
//! operand in scalar context. Mutations need the underlying lvalue.
use super::*;

pub(super) fn array_base(n: Expr<'_>) -> Expr<'_> {
    if n.kind() == "array_deref_expression" {
        return n.first().unwrap_or(n);
    }
    let Some(base) = n.child("varname").and_then(Expr::first) else {
        return n;
    };
    match base.kind() {
        "scalar" => base,
        "block" => match base.children().as_slice() {
            [stmt] if stmt.kind() == "expression_statement" && stmt.children().len() == 1 => {
                stmt.first().unwrap_or(base)
            }
            _ => base,
        },
        _ => n,
    }
}
impl Check<'_> {
    pub(super) fn array_type(&mut self, n: Expr<'_>) -> Ty {
        let base = array_base(n);
        if base.id() == n.id() {
            return self.read(n);
        }
        let ty = self.scalar(base);
        if matches!(ty, Object(_)) {
            // A class can bless an array or overload array dereferencing.
            return Unknown;
        }
        // A choice of references expands each alternative before joining.
        if let Union(arms) = &ty
            && arms.iter().all(|a| matches!(a, Array(_) | TupleRef(_)))
        {
            return arms
                .iter()
                .cloned()
                .map(|a| match a {
                    Array(t) => *t,
                    TupleRef(v) => v.into_iter().fold(Never, Ty::join),
                    _ => unreachable!(),
                })
                .fold(Never, Ty::join)
                .array();
        }
        ty
    }
    pub(super) fn array_target(&mut self, n: Expr<'_>) -> (Ty, bool) {
        let base = array_base(n);
        let mut root = base;
        let mut binding = self.program.binding(root);
        while matches!(
            root.kind(),
            "hash_element_expression" | "array_element_expression"
        ) {
            let Some(parent) = root.first() else { break };
            binding = self.element_binding(root, parent);
            root = parent;
        }
        let flexible = self.binding_bound(&binding).is_none() && self.env.contains_key(&binding);
        let ty = if matches!(
            base.kind(),
            "hash_element_expression" | "array_element_expression"
        ) {
            self.element(base, true)
        } else {
            self.array_type(n)
        };
        (ty, flexible)
    }
}
