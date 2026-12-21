//! Source claims and instantiated function requirements share a proof context.
use crate::{
    Evidence, Report, Span,
    extension::literal,
    rules::Rules,
    signature,
    syntax::Expr,
    types::{Judgment, Names, Verdict},
};

// Fail closed if an assertion was hidden in control flow that the declaration
// pass would skip. Only direct statements of a top-level BEGIN are obligations.
pub(crate) fn check_claim_positions(root: Expr<'_>, out: &mut Report) {
    if !root.text().contains("prove") && !root.text().contains("assert_subtype") {
        return;
    }
    let mut allowed = std::collections::BTreeSet::new();
    for phase in root
        .children()
        .into_iter()
        .filter(|x| x.kind() == "phaser_statement" && x.text().starts_with("BEGIN"))
    {
        if let Some(block) = phase.child("block") {
            for stmt in block.children() {
                if let Some(call) = stmt.first().filter(|x| x.get("function") == "prove") {
                    allowed.insert(call.span().start);
                }
            }
        }
    }
    let mut todo = vec![root];
    while let Some(node) = todo.pop() {
        if node.get("function") == "assert_subtype" {
            out.emit(
                node.span(),
                "InvalidClaim",
                "removed assertion syntax, use prove 'A <: B'",
            );
        }
        if node.get("function").rsplit("::").next() == Some("prove")
            && !allowed.contains(&node.span().start)
        {
            out.emit(
                node.span(),
                "InvalidClaim",
                "prove must be a direct statement in BEGIN",
            );
        }
        todo.extend(node.children());
    }
}

pub(crate) fn claim(n: Expr<'_>, names: &Names, out: &mut Report) {
    let args = n.field("arguments").map(Expr::list).unwrap_or_default();
    let [arg] = args.as_slice() else {
        out.emit(
            n.span(),
            "InvalidClaim",
            "prove takes one literal proposition",
        );
        return;
    };
    match literal(*arg)
        .ok_or_else(|| "expected a literal proposition".to_owned())
        .and_then(|s| signature::judgment(s, names))
    {
        Ok(goal) => out.require(n.span(), &goal, &[]),
        Err(e) => out.emit(n.span(), "InvalidClaim", e),
    }
}

#[derive(Debug)]
pub(crate) struct Obligation {
    span: Span,
    goal: Judgment,
    given: Vec<Judgment>,
}

impl Report {
    pub(crate) fn require(&mut self, span: Span, goal: &Judgment, given: &[Judgment]) {
        self.pending.push(Obligation {
            span,
            goal: goal.clone(),
            given: given.to_vec(),
        });
    }

    // Only the final inference pass discharges obligations. Provisional
    // argument types must not create stale failures or exported witnesses.
    pub(crate) fn finish(&mut self, rules: &Rules, supplied: Option<&[Evidence]>) {
        let pending = std::mem::take(&mut self.pending);
        // Body inference and provider observations are reconstructed from the
        // source snapshot. Never accept a submitted observation as an input.
        let traces = std::mem::take(&mut self.evidence);
        if supplied.is_some_and(|xs| xs.len() != pending.len() + traces.len()) {
            self.emit(0..0, "InvalidProof", "wrong number of source proofs");
            return;
        }
        if supplied.is_some_and(|xs| xs[pending.len()..] != traces) {
            self.emit(0..0, "InvalidProof", "incorrect effect inference trace");
            return;
        }
        for (i, request) in pending.into_iter().enumerate() {
            match request.solve(rules, supplied.map(|xs| &xs[i])) {
                Ok(e) => self.evidence.push(e),
                Err(e) => self.emit(
                    request.span,
                    if supplied.is_some() {
                        "InvalidProof"
                    } else {
                        "Unproven"
                    },
                    format!("{}: {e}", request.goal),
                ),
            }
        }
        self.evidence.extend(traces);
    }
}
impl Obligation {
    fn solve(&self, rules: &Rules, proof: Option<&Evidence>) -> Result<Evidence, String> {
        let goal = self.goal.to_string();
        if proof.is_some_and(|p| p.goal != goal || p.span != self.span) {
            return Err("wrong source position or proposition".into());
        }
        let steps = match &self.goal {
            Judgment::Effects(Some(a), Some(b)) => {
                let trace = a.inclusion(b, &self.given).ok_or("effect bound exceeded")?;
                if proof.is_some_and(|p| p.steps != trace) {
                    return Err("incorrect effect proof".into());
                }
                trace
            }
            Judgment::Subtype(a, b) if !a.uncertain() && !b.uncertain() => {
                let mut trace = vec![];
                if crate::subtype::check(a, b, &self.given, Some(&mut trace)) != Verdict::Ok {
                    return Err("no structural derivation".into());
                }
                if proof.is_some_and(|p| p.steps != trace) {
                    return Err("incorrect structural proof".into());
                }
                trace
            }
            Judgment::Predicate(name, args) if !args.iter().any(|t| t.uncertain()) => {
                rules.witness(name, args, &self.given, proof.map(|p| p.steps.as_slice()))?
            }
            _ => return Err("missing type evidence".into()),
        };
        Ok(Evidence {
            span: self.span.clone(),
            goal,
            steps,
        })
    }
}
