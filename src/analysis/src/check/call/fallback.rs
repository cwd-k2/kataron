//! Last-resort Perl semantics and structural requirements. Reach this
//! point only when source, rules and library contracts had no target.
use super::*;

impl Check<'_> {
    pub(super) fn fallback(
        &mut self,
        call: Call<'_, '_>,
        owner: Option<&str>,
        args: Vec<(Expr<'_>, Ty)>,
        spread: bool,
    ) -> Ty {
        let Call { site: n, name, .. } = call;
        if call.kind == Kind::Method {
            if !spread && let Some(spec) = crate::stdlib::api::fallback(name, args.len() - 1) {
                return self.library_call(n, spec, &args[1..], false, owner);
            }
            if !spread
                && crate::source::identifier(name)
                && self.demand(n, args[0].0, &args[0].1, Some(name), &args[1..])
            {
                return Unknown;
            }
            return self.unresolved(n, &args[1..], format!("unresolved method {name}"));
        }
        if !spread
            && call.kind == Kind::Callback
            && let Some(site) = n.first()
            && self.demand(n, site, &Unknown, None, &args)
        {
            return Unknown;
        }
        // Local subs and explicit providers were resolved first.
        if crate::syntax::retired_declaration(name, n.text()) {
            self.out.emit(
                n.span(),
                "Syntax",
                "expected def, impl or where for a declaration",
            );
            self.unknown_effect();
            return Unknown;
        }
        let target = if name.is_empty() { "coderef" } else { name };
        self.unresolved(n, &args, format!("unresolved call to {target}"))
    }
    pub(super) fn unresolved(
        &mut self,
        n: Expr<'_>,
        args: &[(Expr<'_>, Ty)],
        message: String,
    ) -> Ty {
        self.unknown_effect();
        self.body.flow.facts = Default::default();
        for (arg, _) in args {
            self.escaped(*arg, false);
        }
        self.out.emit(n.span(), "Unchecked", message);
        Unknown
    }
}
