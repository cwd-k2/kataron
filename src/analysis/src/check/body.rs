//! One inference frame. Each component controls how its evidence crosses
//! a lexical scope or a branch. Ordinary subroutines start with a fresh frame.
use super::*;

#[derive(Default, Copy, Clone, PartialEq)]
pub(super) enum Arguments {
    #[default]
    Original,
    Shifted(usize, usize),
    Modified,
}

#[derive(Default, Clone)]
pub(super) struct Body {
    pub(super) preview: bool,
    pub(super) probe: Option<flow::nested::Probe>,
    pub(super) routine: String,
    pub(super) definition: Option<usize>,
    pub(super) recursive: bool,
    pub(super) params: Parameters,
    pub(super) result: Results,
    pub(super) flow: ControlFlow,
    pub(super) callback: Callbacks,
    pub(super) tests: Predicates,
    pub(super) values: Values,
    pub(super) effects: effects::EffectLog,
}

#[derive(Default, Clone)]
pub(super) struct Parameters {
    pub(super) positions: BTreeMap<usize, usize>,
    pub(super) constraints: BTreeMap<usize, Ty>,
    pub(super) text_cases: BTreeSet<usize>,
    pub(super) optional: BTreeSet<usize>,
    pub(super) open: bool,
    pub(super) arguments: Arguments,
    pub(super) invocant: Option<usize>,
    pub(super) classes: &'static [String],
    pub(super) named: BTreeSet<usize>,
    pub(super) demands: index::Demands,
}

#[derive(Default, Clone)]
pub(super) struct ControlFlow {
    pub(super) exits: bool,
    pub(super) stores: BTreeSet<usize>,
    pub(super) writes: BTreeSet<usize>,
    pub(super) facts: order::Facts,
    pub(super) loop_exits: Vec<Vec<Env>>,
}

#[derive(Default, Clone)]
pub(super) struct Callbacks {
    pub(super) prefix: usize,
    pub(super) inputs: BTreeMap<usize, Vec<Ty>>,
    pub(super) writes: BTreeMap<usize, BTreeMap<usize, Ty>>,
}

#[derive(Default, Clone)]
pub(super) struct Predicates {
    pub(super) numeric_tests: BTreeSet<usize>,
    pub(super) digit_calls: BTreeSet<(usize, usize)>,
    pub(super) version_calls: BTreeSet<(usize, usize)>,
    pub(super) isa_tests: BTreeMap<usize, String>,
    pub(super) conditional_input: Option<index::Tag>,
    pub(super) counters: BTreeSet<String>,
    pub(super) required_package: Option<String>,
}

#[derive(Default, Clone)]
pub(super) struct Values {
    pub(super) instances: BTreeMap<(usize, usize), index::Instance>,
    pub(super) projections: BTreeMap<(usize, usize), index::Projection>,
}

impl Body {
    pub(super) fn direct_input(&self, site: Expr<'_>) -> Option<usize> {
        if !self.params.open || !self.flow.loop_exits.is_empty() {
            return None;
        }
        let span = site.span();
        match self.params.arguments {
            Arguments::Shifted(start, end) if span == (start..end) => Some(0),
            Arguments::Original => site.argument_index(),
            _ => None,
        }
    }

    // A closure has its own @_ and return/effect boundary. A captured
    // receiver retains its identity only while its slot is unchanged.
    pub(super) fn closure(&self, named: bool) -> Self {
        Self {
            preview: self.preview,
            params: Parameters {
                invocant: self
                    .params
                    .invocant
                    .filter(|id| !self.flow.stores.contains(id)),
                ..Default::default()
            },
            probe: if named { self.probe.clone() } else { None },
            ..Default::default()
        }
    }

    // eval and sort share the parent's argument identities and lexical
    // writes. Their returns and observed effects belong to the inner frame.
    pub(super) fn shared_block(&mut self) -> Self {
        Self {
            preview: self.preview,
            routine: self.routine.clone(),
            params: self.params.shared_block(),
            flow: ControlFlow {
                stores: self.flow.stores.clone(),
                facts: self.flow.facts.clone(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

impl Parameters {
    fn shared_block(&mut self) -> Self {
        Self {
            positions: self.positions.clone(),
            constraints: std::mem::take(&mut self.constraints),
            text_cases: std::mem::take(&mut self.text_cases),
            open: self.open,
            invocant: self.invocant,
            classes: self.classes,
            arguments: self.arguments,
            ..Default::default()
        }
    }
    pub(super) fn absorb(&mut self, inner: Self) {
        self.demands.calls.extend(inner.demands.calls);
        self.demands.numeric.extend(inner.demands.numeric);
        self.constraints = inner.constraints;
        self.text_cases = inner.text_cases;
        self.arguments = inner.arguments;
        self.invocant = inner.invocant;
    }
    pub(super) fn change_arguments(&mut self, change: Arguments) {
        if self.arguments == Arguments::Original {
            self.arguments = change;
        }
    }
    pub(super) fn join_arguments(&mut self, left: Arguments, a: &Ty, b: &Ty) {
        if *b == Never {
            self.arguments = left;
        } else if *a != Never && left != self.arguments {
            self.arguments = Arguments::Modified;
        }
    }
}

impl ControlFlow {
    pub(super) fn absorb(&mut self, inner: Self, merge_paths: bool) {
        self.exits |= inner.exits;
        self.writes.extend(inner.writes);
        self.stores.extend(inner.stores);
        // A throwing path can skip stores. Success-only facts cannot escape.
        self.facts = if merge_paths {
            Default::default()
        } else {
            inner.facts
        };
    }
}
