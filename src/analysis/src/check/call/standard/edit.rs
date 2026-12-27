//! Capture the destination before evaluating arguments. Its contents are
//! sampled afterwards, since an argument can mutate the same storage.
use super::*;

impl Check<'_> {
    pub(super) fn edit_array(
        &mut self,
        site: Expr<'_>,
        args: &[Expr<'_>],
        spec: &Builtin,
    ) -> Option<Ty> {
        let edit = spec.plan.edit.as_ref().expect("validated edit");
        let name = spec.name;
        let target = args[0];
        let base = aggregate_base(target);
        let (mut original, _) = self.array_target(target);
        if original == Never {
            return None;
        }
        let dest = self.destination(base);
        let arguments = crate::ir::is_arguments(target);
        if arguments && self.body.params.open && matches!(original, Tuple(_)) {
            original = Unknown.array();
        }
        let mut indices = Vec::new();
        for (i, &arg) in args[1..].iter().take(edit.defaults.len()).enumerate() {
            let actual = self.scalar(arg);
            if actual == Never {
                return None;
            }
            if !self.numeric_text(arg) {
                self.expect(arg, &Num, &actual, &format!("{name} argument {}", i + 2));
            }
            indices.push(aggregate::decimal_offset(arg.text()));
        }
        let added = self.sequence(
            args.get(edit.defaults.len() + 1..)
                .unwrap_or_default()
                .to_vec(),
        );
        if added == Never {
            return None;
        }
        match dest.as_ref().and_then(|d| d.bound.as_ref()) {
            Some(Tuple(_) | TupleRef(_)) => {
                self.out
                    .emit(site.span(), "TypeMismatch", "cannot resize a fixed tuple");
                return Some(Unknown);
            }
            Some(Array(t)) => self.check_arg(
                site,
                t,
                &crate::types::reduction::elements(added.clone()),
                &format!("{name} replacement"),
            ),
            _ => {}
        }
        let source = dest
            .as_ref()
            .and_then(|d| d.current(&self.env))
            .filter(|ty| !arguments && matches!(ty, Tuple(_) | Array(_)))
            .unwrap_or(original);
        let change = match source {
            Tuple(_) | Array(_) => edit.apply(source, indices, added),
            _ => Err(format!("cannot establish {name} target")),
        };
        let (updated, list) = match change {
            Ok(pair) => pair,
            Err(reason) => {
                self.out.emit(site.span(), "Unchecked", reason);
                (Unknown, Unknown)
            }
        };
        if let Some(dest) = dest {
            self.commit_array(dest, updated);
        } else {
            self.escaped(base, false);
            self.out.emit(
                target.span(),
                "Unchecked",
                format!("cannot track {name} destination"),
            );
        }
        if list != Unknown && list.uncertain() {
            self.out.emit(
                site.span(),
                "Unchecked",
                format!("{name} has unknown element types"),
            );
        }
        Some(list)
    }
}
