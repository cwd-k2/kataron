//! Export a proven return only when its inputs and operation can be matched
//! against the live CV. Types come from the final analysis, never a second
//! expression evaluator. No caller-provided assumptions cross this boundary.
use crate::{
    Document, Reports,
    index::{self, Function, Index},
    syntax::Expr,
    types::{Ty, Verdict},
};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, serde::Serialize)]
pub struct RuntimeProof {
    pub file: String,
    pub function: String,
    pub shape: String,
}

pub(crate) fn collect(
    docs: &BTreeMap<String, Document>,
    reports: &Reports,
    functions: &Index,
) -> Vec<RuntimeProof> {
    if reports
        .values()
        .any(|r| r.issues.iter().any(|d| d.code != "Unchecked"))
    {
        return vec![];
    }
    let mut proofs = Vec::new();
    for (file, doc) in docs {
        let report = &reports[file];
        let types: HashMap<_, _> = report.expressions.iter().map(|(s, t)| (s, t)).collect();
        for (pkg, sub) in index::declarations(doc.root()) {
            let Some(name) = sub.field("name") else {
                continue;
            };
            let function = index::qualify(pkg, name.text());
            let Some(f) = functions.get(&function) else {
                continue;
            };
            if f.def.file != *file || f.def.span != name.span() {
                continue;
            }
            let span = sub.span();
            let i = report.issues.partition_point(|d| d.span.start < span.start);
            if report
                .issues
                .get(i)
                .is_some_and(|d| d.span.start < span.end)
            {
                continue;
            }
            let Some(expr) = result(sub) else { continue };
            let Some(ty) = types.get(&expr.span()) else {
                continue;
            };
            if let Some(shape) = witness(f, sub, expr, ty) {
                proofs.push(RuntimeProof {
                    file: file.clone(),
                    function,
                    shape,
                });
            }
        }
    }
    proofs
}

fn result(sub: Expr<'_>) -> Option<Expr<'_>> {
    let body = sub.field("body")?.children();
    let [stmt] = body.as_slice() else { return None };
    let mut expr = stmt.first()?;
    if expr.kind() == "return_expression" {
        expr = expr.first()?;
    }
    Some(expr)
}

fn witness(f: &Function, sub: Expr<'_>, expr: Expr<'_>, ty: &Ty) -> Option<String> {
    use Ty::*;
    let sig = &f.sig;
    // No references, overloaded operators, dynamic validators or assumptions.
    if !f.annotated
        || sig.args.is_empty()
        || f.minimum != sig.args.len()
        || !sig.requires.is_empty()
        || !sig.args.iter().all(|t| matches!(t, Int | Num | Str | Bool))
        || !matches!(sig.ret, Int | Num | Str | Bool)
        || crate::subtype::check(ty, &sig.ret, &[], None) != Verdict::Ok
    {
        return None;
    }

    let ops = operations(sub, expr, &sig.ret)?;
    let args = sig
        .args
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" ");
    Some(format!("{} {args} : {ops}", sig.ret))
}

fn operations(sub: Expr<'_>, expr: Expr<'_>, result: &Ty) -> Option<String> {
    let params = index::params(sub);
    let operand = |e: Expr<'_>| match e.kind() {
        "scalar" => params
            .iter()
            .position(|p| p.child("scalar").is_some_and(|v| v.text() == e.text()))
            .map(|i| format!("p{i}")),
        "number" => e
            .text()
            .parse::<u32>()
            .ok()
            .filter(|n| n.to_string() == e.text())
            .map(|n| format!("i{n}")),
        _ => None,
    };
    // Translate syntax to stock Perl op names. An arithmetic Int result
    // alone does not guarantee that Perl cannot promote it on overflow.
    Some(match expr.kind() {
        "scalar" => operand(expr)?,
        "logical_not_expression" | "unary_expression"
            if matches!(expr.get("operator"), "!" | "not") =>
        {
            format!("{} not", operand(expr.first()?)?)
        }
        "func1op_call_expression" if matches!(expr.get("function"), "length" | "defined") => {
            format!("{} {}", operand(expr.first()?)?, expr.get("function"))
        }
        "binary_expression" | "equality_expression" | "relational_expression" => {
            let op = match expr.get("operator") {
                "==" => "eq",
                "!=" => "ne",
                "<" => "lt",
                "<=" => "le",
                ">" => "gt",
                ">=" => "ge",
                "eq" => "seq",
                "ne" => "sne",
                "lt" => "slt",
                "le" => "sle",
                "gt" => "sgt",
                "ge" => "sge",
                "+" if *result == Ty::Num => "add",
                "-" if *result == Ty::Num => "subtract",
                "*" if *result == Ty::Num => "multiply",
                _ => return None,
            };
            format!(
                "{} {} {op}",
                operand(expr.field("left")?)?,
                operand(expr.field("right")?)?
            )
        }
        _ => return None,
    })
}
