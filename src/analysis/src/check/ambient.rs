//! Perl-provided storage has no lexical declaration. Keep its flow facts
//! separate from source locations used for navigation and argument inference.
use super::*;
use crate::stdlib::environment::{self, Ambient, Form};

impl Slot {
    pub(super) fn implicit(current: Ty) -> Self {
        Self {
            referent: None,
            witnesses: None,
            current,
            def: usize::MAX..usize::MAX,
            identity: None,
            origins: Default::default(),
            shape: None,
            relation: Relation::None,
            numeric: false,
        }
    }
    pub(super) fn is_implicit(&self) -> bool {
        self.def.start == usize::MAX
    }
}

impl Check<'_> {
    pub(super) fn incoming(&self, key: &Binding) -> Ty {
        if let Some(s) = self.env.get(key) {
            return s.current.clone();
        }
        self.ambient(key).map_or(Unknown, |spec| spec.read.clone())
    }

    pub(super) fn ambient(&self, key: &Binding) -> Option<&'static Ambient> {
        let Binding::Named(name) = key else {
            return None;
        };
        if self.env.contains_key(key) {
            return None;
        }
        environment::name(name)
    }

    pub(super) fn ambient_map(&self, node: Expr<'_>) -> Option<&'static Ambient> {
        if node.kind() != "hash_element_expression" {
            return None;
        }
        self.ambient(&self.element_binding(node, node.first()?))
            .filter(|a| a.write.is_some())
    }

    pub(super) fn host_expression(&mut self, n: Expr<'_>, spec: &Form) -> Ty {
        if !spec.row.is_empty() {
            self.observe(n, spec.label, &spec.row);
        }
        spec.result.clone()
    }
}

// Ambient hashes have no declaration span. Reusing the synthetic slot
// identifier would merge evidence for unrelated package variables.
impl Check<'_> {
    pub(super) fn ambient_hash(&self, owner: &Binding, write: bool) -> Option<Ty> {
        let spec = self.ambient(owner)?;
        let dest = spec.write.as_ref()?;
        Some(if write { dest } else { &spec.read }.clone())
    }

    pub(super) fn ambient_guard(&mut self, condition: Expr<'_>, truth: bool) {
        let mut test = crate::ir::ungroup(condition);
        let mut positive = truth;
        while matches!(test.get("operator"), "!" | "not")
            && let Some(arg) = test.first()
        {
            positive = !positive;
            test = crate::ir::ungroup(arg);
        }
        if !positive {
            return;
        }
        // Never replay an earlier read from a compound test after the
        // right operand may have modified process state.
        let instruction = self.program.instruction(test);
        if matches!(
            self.standard_input(test),
            Some(crate::stdlib::Evaluation::Probe { defined: true })
        ) && let [only] = instruction.inputs.as_slice()
        {
            test = crate::ir::ungroup(*only);
        }
        if test.kind() != "hash_element_expression" {
            return;
        }
        let (Some(base), Some(key)) = (
            test.first(),
            test.field("key").and_then(crate::extension::literal),
        ) else {
            return;
        };
        let owner = self.element_binding(test, base);
        if self.ambient_hash(&owner, false).is_some() {
            self.body
                .flow
                .facts
                .ambient
                .entry(owner)
                .or_default()
                .insert(key.into());
        }
    }

    pub(super) fn finish_ambient_access(&mut self, n: Expr<'_>) {
        if !self.body.flow.facts.ambient.is_empty()
            && (matches!(
                n.kind(),
                "localization_expression"
                    | "substitution_regexp"
                    | "transliteration_expression"
                    | "undef_expression"
                    | "refgen_expression"
                    | "eval_expression"
                    | "require_expression"
                    | "preinc_expression"
                    | "postinc_expression"
            ) || n.kind() == "assignment_expression"
                && n.field("left")
                    .is_some_and(|v| v.kind() != "variable_declaration"))
        {
            self.body.flow.facts.ambient.clear();
        }
    }
}
