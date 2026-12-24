//! Export a proof only when its inputs and operation can be matched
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pads: Vec<Local>,
}

/// Source identity and the initializer's inferred type. Perl supplies the
/// actual PAD offset only after matching every instruction in the body.
#[derive(Debug, serde::Serialize)]
pub struct Local {
    pub name: String,
    pub start: usize,
    pub inferred: String,
    pub declared: Option<String>,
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
            if let Some((shape, pads)) = witness(f, sub, &types) {
                proofs.push(RuntimeProof {
                    file: file.clone(),
                    function,
                    shape,
                    pads,
                });
            }
        }
    }
    proofs
}

fn primitive(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Num | Ty::Str | Ty::Bool)
}

struct Slot {
    operand: String,
    contract: Option<Ty>,
}

type Slots<'a> = BTreeMap<&'a str, Slot>;
type Types<'a> = HashMap<&'a crate::Span, &'a Ty>;

fn witness(f: &Function, sub: Expr<'_>, types: &Types<'_>) -> Option<(String, Vec<Local>)> {
    let sig = &f.sig;
    if !f.annotated
        || f.minimum != sig.args.len()
        || !sig.requires.is_empty()
        || !sig.args.iter().all(primitive)
        || !primitive(&sig.ret)
    {
        return None;
    }
    let body = sub.field("body")?.children();
    let (tail, stores) = body.split_last()?;
    let mut expr = tail.first()?;
    if expr.kind() == "return_expression" {
        expr = expr.first()?;
    }
    let ty = types.get(&expr.span())?;
    if crate::subtype::check(ty, &sig.ret, &[], None) != Verdict::Ok {
        return None;
    }
    let mut slots = BTreeMap::new();
    for (i, p) in index::params(sub).iter().enumerate() {
        slots.insert(
            p.child("scalar")?.text(),
            Slot {
                operand: format!("p{i}"),
                contract: None,
            },
        );
    }
    let mut pads = Vec::new();
    let mut ops = String::new();
    // Only a complete, straight-line body can prove the absence of aliases.
    // No skipped statements, other attributes, or calls between stores.
    for stmt in stores {
        store(*stmt, types, &mut slots, &mut pads, &mut ops)?;
    }
    // XS already validates standalone constants when constructing the CV.
    if pads.is_empty() && (sig.args.is_empty() || expr.kind() == "number") {
        return None;
    }
    ops.push_str(&operations(&slots, expr, &sig.ret)?);
    let contract = std::iter::once(&sig.ret)
        .chain(&sig.args)
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" ");
    Some((format!("{contract} : {ops}"), pads))
}

fn local_type(attrs: Expr<'_>) -> Option<Ty> {
    let attrs = attrs.children();
    let [attr] = attrs.as_slice() else {
        return None;
    };
    if attr.get("name") != "T" {
        return None;
    }
    crate::signature::primitive(attr.get("value"))
}

fn store<'a>(
    stmt: Expr<'a>,
    types: &Types,
    slots: &mut Slots<'a>,
    pads: &mut Vec<Local>,
    ops: &mut String,
) -> Option<()> {
    let assign = stmt.first()?;
    if stmt.kind() != "expression_statement"
        || stmt.children().len() != 1
        || assign.kind() != "assignment_expression"
        || assign.get("operator") != "="
    {
        return None;
    }
    let lhs = assign.field("left")?;
    let rhs = assign.field("right")?;
    let actual = *types.get(&rhs.span())?;
    let intro = lhs.kind() == "variable_declaration";
    let (var, declared) = if intro {
        let var = lhs.field("variable")?;
        if lhs.text().split_whitespace().next()? != "my" || slots.contains_key(var.text()) {
            return None;
        }
        let ty = match lhs.field("attributes") {
            Some(attrs) => Some(local_type(attrs)?),
            None => None,
        };
        (var, ty)
    } else {
        // Only an annotated local has a store contract. Never modify an input.
        (lhs, Some(slots.get(lhs.text())?.contract.clone()?))
    };
    let target = declared.as_ref().unwrap_or(actual);
    if var.kind() != "scalar"
        || !var.text().is_ascii()
        || !primitive(actual)
        || !primitive(target)
        || crate::subtype::check(actual, target, &[], None) != Verdict::Ok
    {
        return None;
    }
    // Num arithmetic may promote, even when flow analysis predicts Int.
    // A copied local must satisfy the target at its storage bound too.
    if let Some(bound) = slots.get(rhs.text()).and_then(|s| s.contract.as_ref()) {
        if crate::subtype::check(bound, target, &[], None) != Verdict::Ok {
            return None;
        }
    }
    ops.push_str(&operations(slots, rhs, target)?);
    if intro {
        let attr = declared
            .as_ref()
            .map_or("-".into(), |ty| format!("T({ty})"));
        ops.push_str(&format!(" my {} {attr} ; ", var.text()));
        slots.insert(
            var.text(),
            Slot {
                operand: format!("l{}", pads.len()),
                contract: declared.clone(),
            },
        );
        pads.push(Local {
            name: var.text().into(),
            start: var.span().start,
            inferred: actual.to_string(),
            declared: declared.map(|t| t.to_string()),
        });
    } else {
        ops.push_str(&format!(" set {} ; ", slots[var.text()].operand));
    }
    Some(())
}

fn operations(slots: &Slots<'_>, expr: Expr<'_>, result: &Ty) -> Option<String> {
    let operand = |e: Expr<'_>| match e.kind() {
        "scalar" => slots.get(e.text()).map(|s| s.operand.clone()),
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
        "scalar" | "number" => operand(expr)?,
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
