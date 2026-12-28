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
    pub(super) late_result: bool,
    pub(super) native_method: bool,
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
    // All incoming scalar slots can carry a shared reference. Only
    // unconstrained slots participate in call-site inference (positions).
    pub(super) declared_inputs: BTreeMap<usize, usize>,
    // Only propagate text uses from the straight-line entry of a routine.
    pub(super) past_decision: bool,
    pub(super) positions: BTreeMap<usize, usize>,
    pub(super) converted_references: BTreeSet<usize>,
    pub(super) constraints: BTreeMap<usize, Ty>,
    pub(super) text_cases: BTreeSet<usize>,
    pub(super) optional: BTreeSet<usize>,
    pub(super) open: bool,
    pub(super) arguments: Arguments,
    // Only this decision immediately follows the interface input prologue.
    pub(super) entry_branch: Option<usize>,
    pub(super) invocant: Option<usize>,
    pub(super) classes: &'static [String],
    pub(super) named: BTreeSet<usize>,
    // Declaration and first unconsumed input from the parameter prologue.
    pub(super) tail: Option<(usize, usize)>,
    pub(super) demands: index::Demands,
}

#[derive(Default, Clone)]
pub(super) struct LoopFrame {
    pub site: usize,
    pub last: Vec<Env>,
    pub next: Vec<Env>,
    pub redo: Vec<Env>,
}

impl LoopFrame {
    pub fn new(site: usize) -> Self {
        Self {
            site,
            ..Self::default()
        }
    }
    pub fn exits(self) -> impl Iterator<Item = Env> {
        self.last.into_iter().chain(self.next).chain(self.redo)
    }
}

#[derive(Default, Clone)]
pub(super) struct ControlFlow {
    // Entry and all observed non-local exits for the current eval only.
    pub(super) caught: Option<Env>,
    pub(super) links: Vec<(flow::Destination, flow::Destination)>,
    pub(super) exits: bool,
    pub(super) callback_stores: BTreeMap<usize, Ty>,
    pub(super) stores: BTreeSet<usize>,
    pub(super) writes: BTreeSet<usize>,
    pub(super) facts: order::Facts,
    pub(super) loop_exits: Vec<LoopFrame>,
}

#[derive(Default, Clone)]
pub(super) struct Callbacks {
    pub(super) prefix: usize,
    pub(super) inputs: BTreeMap<usize, Vec<Ty>>,
    pub(super) writes: BTreeMap<usize, BTreeMap<usize, Ty>>,
}

#[derive(Default, Clone)]
pub(super) struct Predicates {
    // Record the operation actually selected by name resolution. A shadowing
    // function must never establish a builtin guard by its spelling alone.
    pub(super) standard: BTreeMap<usize, &'static crate::stdlib::Plan<'static>>,
    pub(super) evaluated_right: BTreeMap<usize, flow::RightEdge>,
    pub(super) initialized: BTreeMap<usize, Vec<Binding>>,
    pub(super) success_lists: BTreeMap<usize, Ty>,
    pub(super) cache_tests: BTreeMap<usize, &'static str>,
    pub(super) byte_bounds: BTreeMap<usize, usize>,
    pub(super) prototypes: BTreeMap<usize, &'static crate::stdlib::api::Contract<'static>>,
    pub(super) numeric_calls: BTreeMap<(usize, usize), NumericUse>,
    pub(super) comparison_calls: BTreeSet<(usize, usize)>,
    pub(super) class_tests: BTreeMap<usize, String>,
    pub(super) conditional_input: Option<index::Tag>,
    pub(super) counters: BTreeSet<String>,
    pub(super) required_package: Option<String>,
}

#[derive(Default, Clone)]
pub(super) struct Values {
    // One output in list context, independently of its type.
    pub(super) single_results: BTreeSet<usize>,
    pub(super) record_results: BTreeSet<usize>,
    pub(super) readonly_slots: BTreeSet<usize>,
    // Only the direct return of this exact call can forward its condition.
    pub(super) defined_calls: BTreeMap<usize, usize>,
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
                links: self.flow.links.clone(),
                callback_stores: self.flow.callback_stores.clone(),
                stores: self.flow.stores.clone(),
                facts: self.flow.facts.clone(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

impl Parameters {
    pub(super) fn input_position(&self, site: &usize) -> Option<usize> {
        self.positions
            .get(site)
            .or_else(|| self.declared_inputs.get(site))
            .copied()
    }

    fn shared_block(&mut self) -> Self {
        Self {
            past_decision: true,
            declared_inputs: self.declared_inputs.clone(),
            positions: self.positions.clone(),
            converted_references: self.converted_references.clone(),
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
        self.converted_references = inner.converted_references;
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
    pub(super) fn link(&mut self, edge: (flow::Destination, flow::Destination)) {
        if !self.links.contains(&edge) {
            self.links.push(edge);
        }
    }
    // Record values at the store itself. A return can remove the entire
    // writing path from the environment at the normal end of a closure.
    pub(super) fn track_captures(&mut self, env: &Env) {
        self.callback_stores.extend(
            env.values()
                .filter(|s| !s.is_implicit())
                .map(|s| (s.def.start, Never)),
        );
    }
    pub(super) fn record_store(&mut self, id: usize, value: &Ty) {
        if let Some(writes) = self.callback_stores.get_mut(&id) {
            *writes = writes.clone().join(value.clone());
        }
    }
    pub(super) fn absorb(&mut self, inner: Self, merge_paths: bool) {
        // A copy made before an exception can survive the eval.
        for link in inner.links {
            self.link(link);
        }
        self.exits |= inner.exits;
        self.writes.extend(inner.writes);
        self.stores.extend(inner.stores);
        for (site, value) in inner.callback_stores {
            self.record_store(site, &value);
        }
        // A throwing path can skip stores. Success-only facts cannot escape.
        self.facts = if merge_paths {
            Default::default()
        } else {
            inner.facts
        };
    }
}
