//! Perl-provided storage has no lexical declaration. Keep its flow facts
//! separate from source locations used for navigation and argument inference.
use super::*;

impl Slot {
    pub(super) fn implicit(current: Ty) -> Self {
        Self {
            referent: None,
            witnesses: None,
            current,
            def: usize::MAX..usize::MAX,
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
        match key {
            Binding::Named(name) if name == "@ARGV" => Str.array(),
            _ => Unknown,
        }
    }
    pub(super) fn readline(&mut self, n: Expr<'_>) -> Ty {
        self.observe(n, "readline", &Effects::label("IO"));
        builtins::contexts(Str.nullable(), Str.array())
    }
}
