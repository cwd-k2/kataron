//! Dynamic package slots last through the current block. A new slot identity
//! lets the normal block exit restore the old value and its alias information.
use super::*;

impl Check<'_> {
    pub(super) fn local_scalars(&mut self, site: Expr<'_>, init: Option<Expr<'_>>) -> Option<Ty> {
        let target = site.first()?;
        let vars = target.list();
        if vars.is_empty()
            || vars
                .iter()
                .any(|v| v.kind() != "scalar" || v.text().starts_with("$$"))
        {
            return None;
        }
        let single = target.kind() == "scalar";
        // Perl evaluates RHS values against the old bindings.
        let mut values = match init {
            None => vec![Undef; vars.len()],
            Some(r) if single => vec![self.scalar(r)],
            Some(r) => match self.sequence(r.list()) {
                Tuple(values) => values,
                Never => return Some(Never),
                _ => vec![Unknown; vars.len()],
            },
        };
        if values.contains(&Never) {
            return Some(Never);
        }
        // List assignment returns the assigned slots in list context.
        values.resize(vars.len(), Undef);
        self.observe(site, "local", &Effects::label("State"));
        for (i, var) in vars.iter().enumerate() {
            let key = self.program.binding(*var);
            let value = values[i].clone();
            if let Some(bound) = self.binding_bound(&key).cloned() {
                self.check_arg(init.unwrap_or(*var), &bound, &value, "localized value");
            }
            // Magic variables such as $! and $@ can change as a side effect
            // of other operations. Never freeze them at their initial value.
            let plain = crate::source::module_name(&var.text()[1..]) && var.text() != "$_";
            if !plain {
                values[i] = Unknown;
            }
            let mut slot = Slot::implicit(values[i].clone());
            slot.def = var.span();
            slot.origins.insert(var.span().start);
            self.env.insert(key, slot);
            if let Some(rhs) = init.filter(|_| single && plain) {
                self.alias(*var, rhs);
                self.relate(*var, rhs);
            }
        }
        Some(if single {
            values[0].clone()
        } else {
            builtins::contexts(
                if init.is_some() {
                    Int
                } else {
                    values.last()?.clone()
                },
                Tuple(values),
            )
        })
    }
}
