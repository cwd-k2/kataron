//! Select a calling convention and emit argument and result checks.
use super::{Emitter, native};
use crate::schema::descriptor;
use kataron::{
    source,
    syntax::Expr,
    types::{Sig, Ty::*},
};

impl Emitter<'_> {
    pub(super) fn bind_sub(
        &mut self,
        n: Expr<'_>,
        body: Expr<'_>,
        has_result: bool,
    ) -> Result<String, String> {
        let sig = self.annotations.signature(n.span().start)?;
        let name = n.field("name").map_or("closure", Expr::text);
        if self.native && !late_result(n) && native::eligible(n, body, &sig) {
            self.bind_native(n, name, &sig)?;
            return Ok("($Kataron::Runtime::current // +{})".into());
        }
        self.bind_inline(n, body, name, &sig, has_result)
    }

    fn bind_inline(
        &mut self,
        n: Expr<'_>,
        body: Expr<'_>,
        name: &str,
        sig: &Sig,
        has_result: bool,
    ) -> Result<String, String> {
        let start = n.span().start;
        let rt = self.boundary();
        let env = format!("$__kataron_{start}");
        let mut before = format!(" my {env}=+{{}}; ");
        for (param, t) in source::params(n).into_iter().zip(&sig.args) {
            if matches!(t, Unknown | Any) {
                continue;
            }
            let param = param
                .child("scalar")
                .or_else(|| param.child("array"))
                .ok_or("expected scalar or array parameter")?;
            let label = param.text();
            let rest = param.kind() == "array";
            let value = if rest {
                let item = format!("$__kataron_item_{start}");
                before += &format!("for my {item} ({label}) {{ ");
                item
            } else {
                label.to_owned()
            };
            let ty = descriptor(t, self.checked)?;
            if let Fn(_) = t {
                before += &format!(
                    "{value}={rt}->checked({ty},{env},'{name} argument {label}',{value}); "
                );
            } else {
                before += &format!("{rt}->check({ty},{value},{env},'{name} argument {label}'); ");
            }
            if rest {
                before += "} ";
            }
        }
        for g in &sig.requires {
            if let kataron::types::Judgment::Condition(p) = g {
                before += &format!("die 'Kataron: {name} precondition' unless ({p}); ")
            }
        }
        let range = body.span();
        if has_result && !(self.elide && self.projection(n, body, sig)) {
            if self.elide
                && let Some(fast) = self.forward(n, body, sig)
            {
                before += &fast
            }
            let tuple = matches!(sig.ret, Tuple(_));
            if tuple {
                before += &format!(
                    "die \"Kataron: {name} return requires list context\\n\" if defined(wantarray) && !wantarray; "
                );
            }
            let result = if late_result(n) {
                // Capture the original invocant before the method can rebind it.
                let class = if n.native_method() {
                    "__CLASS__".to_owned()
                } else {
                    let var = source::params(n)
                        .first()
                        .and_then(|p| p.child("scalar"))
                        .ok_or("missing receiver")?
                        .text();
                    format!("(ref({var}) || {var})")
                };
                let saved = format!("$__kataron_class_{start}");
                before += &format!(" my {saved}={class}; ");
                crate::schema::receiver_descriptor(&sig.ret, self.checked, &saved)?
            } else {
                descriptor(&sig.ret, self.checked)?
            };
            let check = format!("{rt}->result({result},{env},'{name} return'");
            self.edits.at(range.start + 1, before);
            super::returns::guard(self.edits, body, check, tuple);
        } else {
            self.edits.at(range.start + 1, before)
        }
        if n.top_level()
            && n.field("name").is_some()
            && has_result
            && sig.vars.is_empty()
            && matches!(
                sig.ret,
                Int | Num
                    | Bool
                    | Str
                    | Undef
                    | Array(_)
                    | Hash(_)
                    | Record(_)
                    | TupleRef(_)
                    | Tuple(_)
            )
        {
            let key = source::qualify(self.pkg, name);
            let slot = format!("$__kataron_cv_{start}");
            self.edits.at(
                n.span().end,
                format!(" my {slot}; BEGIN {{ {slot}=\\&{key} }} "),
            );
            self.callees.insert(key, (slot, sig.ret.clone()));
        }
        Ok(env)
    }
    // Only the exact, already guarded CV may discharge a forwarding result.
    // Calling through the captured reference prevents a second symbol lookup.
    fn forward(&self, n: Expr<'_>, body: Expr<'_>, sig: &Sig) -> Option<String> {
        let call = single_value(body)?;
        if call.kind() != "function_call_expression" {
            return None;
        }
        let name = call.get("function");
        let key = source::qualify(self.pkg, name);
        let (cv, ret) = self.callees.get(&key)?;
        if ret != &sig.ret || !sig.vars.is_empty() {
            return None;
        }
        let params = source::params(n);
        let args = call.field("arguments").map(Expr::list).unwrap_or_default();
        if !args.iter().all(|a| {
            a.kind() == "scalar"
                && params.iter().any(|p| {
                    p.get("scalar") == a.text()
                        || p.child("scalar").is_some_and(|v| v.text() == a.text())
                })
        }) {
            return None;
        }
        let args = args.iter().map(|a| a.text()).collect::<Vec<_>>().join(",");
        Some(format!(
            "return {cv}->({args}) if defined({cv}) && {cv} == \\&{key}; "
        ))
    }
    fn projection(&self, n: Expr<'_>, block: Expr<'_>, sig: &Sig) -> bool {
        let Some(item) = single_value(block) else {
            return false;
        };
        // Immutable projection of the checked input. A mutation, capture,
        // further call, or even another statement keeps result validation.
        item.kind() == "scalar"
            && source::params(n).iter().zip(&sig.args).any(|(p, t)| {
                *t == sig.ret && p.child("scalar").is_some_and(|v| v.text() == item.text())
            })
    }
}
fn single_value(block: Expr<'_>) -> Option<Expr<'_>> {
    let statements = block.children();
    let [stmt] = statements.as_slice() else {
        return None;
    };
    if stmt.kind() != "expression_statement" || stmt.children().len() != 1 {
        return None;
    }
    let item = stmt.first()?;
    if item.kind() == "return_expression" {
        if item.children().len() != 1 {
            return None;
        }
        return item.first();
    }
    Some(item)
}

fn late_result(n: Expr<'_>) -> bool {
    n.header()
        .is_some_and(|h| h.result.as_deref() == Some("__CLASS__"))
}
