//! Forms which supply their own argument contexts. Once handled here,
//! the ordinary call path must not evaluate the arguments again.
use super::*;

impl Check<'_> {
    pub(super) fn special_form(&mut self, call: Call<'_, '_>) -> Option<Ty> {
        let Call {
            site: n,
            name,
            nodes,
            ..
        } = call;
        if nodes.is_empty()
            && let Some(t) = self.constant(name)
        {
            return Some(t.clone());
        }
        if matches!(name, "exists" | "defined")
            && nodes.len() == 1
            && nodes[0].kind() == "hash_element_expression"
        {
            self.probe_element(nodes[0]);
            return Some(Bool);
        }
        if name == "resolve" {
            if let Some(raw) = n
                .contracts()
                .and_then(|s| s.validations.get(&n.span().start))
            {
                if !nodes.is_empty() {
                    self.out.emit(
                        n.span(),
                        "ArityMismatch",
                        "resolve takes no value arguments",
                    )
                }
                match crate::signature::contract::value(raw, self.names, &self.params) {
                    Ok(t) => match index::dictionary::resolve(self.names, &t) {
                        Ok((_, goals)) => {
                            for goal in goals {
                                self.out.require(n.span(), &goal, &self.given)
                            }
                            return Some(t);
                        }
                        Err(e) => self.out.emit(n.span(), "Unproven", e),
                    },
                    Err(e) => self.out.emit(n.span(), "InvalidType", e),
                }
                return Some(Unknown);
            }
        }
        if name == "validate" {
            if let Some(raw) = n
                .contracts()
                .and_then(|s| s.validations.get(&n.span().start))
            {
                for x in nodes {
                    self.scalar(*x);
                }
                if nodes.len() != 1 {
                    self.out
                        .emit(n.span(), "ArityMismatch", "validate requires one value")
                }
                return Some(
                    crate::signature::contract::value(
                        &format!("Result<{raw}, ValidationError>"),
                        self.names,
                        &self.params,
                    )
                    .unwrap_or_else(|e| {
                        self.out.emit(n.span(), "InvalidType", e);
                        Unknown
                    }),
                );
            }
        }
        if name == "decide" {
            if let Some((arg, domain, _)) = self.decision(n) {
                let ty = self.scalar(arg);
                self.check_arg(arg, &domain, &ty, "predicate");
                return Some(Bool);
            }
        }
        if name == "match" {
            return Some(self.match_arms(n, nodes));
        }
        if matches!(name, "push" | "unshift") && !nodes.is_empty() {
            self.append(n, name, nodes);
            return Some(Int);
        }
        // The Perl grammar can parse CONSTANT - OTHER as a prefix call
        // with a dash-prefixed option before it knows the constant table.
        if n.kind() == "ambiguous_function_call_expression"
            && let Some(value) = self.constant(name).cloned()
            && nodes.len() == 1
            && nodes[0].text().starts_with('-')
        {
            let rhs = self.expr(nodes[0]);
            return Some(rules::binary("-", value, rhs, &self.given));
        }

        None
    }
}
