//! Link public signatures to local implementations by qualified name.
use super::{Function, Index};
use crate::Reports;
use std::collections::BTreeSet;
// A public contract can describe a plain implementation. An explicit
// source contract owns its signature. Keep collisions within each index.
pub(crate) fn attach(idx: &mut Index, contracts: Index, reports: &mut Reports) -> BTreeSet<String> {
    let mut paired = BTreeSet::new();
    for (id, contract) in contracts {
        if let Some(source) = idx.get(&id) {
            paired.insert(source.def.file.clone());
            if conflicts(source, &contract) {
                reports.get_mut(&contract.def.file).unwrap().emit(
                    contract.def.span,
                    "InterfaceConflict",
                    format!("incompatible declaration of {id} in {}", source.def.file),
                );
                continue;
            }
            if source.annotated {
                continue;
            }
        }
        idx.insert(id, contract);
    }
    paired
}

fn conflicts(source: &Function, contract: &Function) -> bool {
    let arity = contract.sig.args.len();
    if source.annotated {
        source.instance != contract.instance
            || source.sig.args != contract.sig.args
            || source.sig.ret != contract.sig.ret
            || source.sig.vars != contract.sig.vars
            || source.sig.requires != contract.sig.requires
            || source.minimum != contract.minimum
            || source.variadic != contract.variadic
            || contract.explicit_effects
                && (!source.explicit_effects || source.sig.effects != contract.sig.effects)
    } else {
        contract.minimum < source.minimum
            || !source.variadic && (arity > source.sig.args.len() || contract.variadic)
    }
}
