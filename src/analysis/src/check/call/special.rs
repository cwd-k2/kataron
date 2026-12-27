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
        if name == "resolve"
            && n.contracts()
                .is_some_and(|s| s.validations.contains_key(&n.span().start))
        {
            if !nodes.is_empty() {
                self.out.emit(
                    n.span(),
                    "ArityMismatch",
                    "resolve takes no value arguments",
                )
            }
            match self.annotations.validation(n.span().start) {
                Ok(t) => match self.annotations.dictionary(n.span().start) {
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
        if name == "validate"
            && n.contracts()
                .is_some_and(|s| s.validations.contains_key(&n.span().start))
        {
            for x in nodes {
                self.scalar(*x);
            }
            if nodes.len() != 1 {
                self.out
                    .emit(n.span(), "ArityMismatch", "validate requires one value")
            }
            return Some(self.annotations.result(n.span().start).unwrap_or_else(|e| {
                self.out.emit(n.span(), "InvalidType", e);
                Unknown
            }));
        }
        if name == "decide"
            && let Some((arg, domain, _)) = self.decision(n)
        {
            let ty = self.scalar(arg);
            self.check_arg(arg, &domain, &ty, "predicate");
            return Some(Bool);
        }
        // The lexical keyword plugin consumes parenthesized calls even
        // when an ordinary sub of the same name exists in this package.
        if name == "decide" && n.kataron_keyword_call() {
            for &arg in nodes {
                self.scalar(arg);
            }
            self.out.emit(n.span(), "InvalidDecision",
                "decide expects a declared predicate here; qualify an ordinary function with its package");
            return Some(Unknown);
        }
        if name == "match" {
            if !n.kataron_keyword_call() && self.lookup(name).is_some() {
                return None;
            }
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
