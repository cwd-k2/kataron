//! Parameter sources for Perl subs without an explicit contract.
use super::*;
use crate::types::Ty;

pub(super) fn signature(n: Expr<'_>, ps: &[Expr<'_>]) -> Sig {
    let vars = if n.child("signature").is_some() {
        ps.iter().filter_map(|p| p.first()).collect()
    } else {
        implicit_parameters(n)
    };
    let mut sig = Sig {
        vars: vec![],
        requires: vec![],
        args: vec![Unknown; vars.len()],
        ret: Unknown,
        effects: None,
    };
    let Some(block) = n.field("body") else {
        return sig;
    };
    let stmts = block.children();
    let Some(result) = stmts.last().and_then(|n| n.first()) else {
        return sig;
    };
    let setup = if n.child("signature").is_some() {
        0
    } else if !vars.is_empty()
        && vars[0].kind() == "scalar"
        && stmts
            .first()
            .and_then(|s| s.first())
            .is_some_and(|s| s.get("right") == "@_")
    {
        1
    } else {
        vars.len()
    };
    if stmts.len() != setup + 1 {
        return sig;
    }
    // A projection or a fresh structure made only from inputs is
    // polymorphic. Avoid generalizing values consumed by other operations.
    let mut pending = vec![result];
    let mut used = std::collections::BTreeSet::new();
    while let Some(site) = pending.pop() {
        match site.kind() {
            "scalar" => {
                used.insert(site.text());
            }
            "return_expression"
            | "list_expression"
            | "parenthesized_expression"
            | "anonymous_hash_expression"
            | "anonymous_array_expression" => pending.extend(site.children()),
            "unary_expression" if site.text().starts_with('+') => pending.extend(site.children()),
            "number"
            | "string_literal"
            | "autoquoted_bareword"
            | "boolean"
            | "undef_expression" => {}
            _ => return sig,
        }
    }
    for (i, v) in vars.iter().enumerate() {
        if used.contains(v.text())
            && v.kind() == "scalar"
            && !ps.get(i).is_some_and(|p| p.field("default").is_some())
        {
            let var = format!("T{}", i + 1);
            sig.vars.push(var.clone());
            sig.args[i] = Var(var);
        }
    }
    sig
}

pub(crate) fn implicit_parameters(n: Expr<'_>) -> Vec<Expr<'_>> {
    let mut vars = vec![];
    let Some(body) = n.field("body") else {
        return vars;
    };
    for stmt in body.children() {
        let Some(assign) = stmt.first() else { break };
        let Some(l) = assign.field("left") else { break };
        if l.kind() != "variable_declaration" {
            break;
        }
        if let Some(v) = l.field("variable") {
            if v.kind() != "scalar"
                || !matches!(assign.get("right"), "shift" | "shift()" | "shift @_")
            {
                break;
            }
            vars.push(v)
        } else if vars.is_empty() && assign.get("right") == "@_" {
            vars.extend(
                l.children()
                    .into_iter()
                    .take_while(|v| matches!(v.kind(), "scalar" | "undef_expression")),
            );
            break;
        } else {
            break;
        }
    }
    vars
}

pub(crate) fn result_bound(sig: &mut Sig, body: Ty) {
    // Avoid retaining an exponentially growing result for recursive
    // structural calls. Callers will see an unchecked result.
    sig.ret = if body.within_budget() { body } else { Unknown };
}
