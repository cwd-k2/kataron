//! Finite call and value summaries shared by workspace snapshots. A path
//! never contains syntax nodes, local bindings or a recursive type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ResultSource {
    Path(Projection),
    NamedFields,
    DefinedIf(usize),
}
impl ResultSource {
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Path(path) => path.label(),
            Self::DefinedIf(i) => format!("defined if arg {} is defined", i + 1),
            Self::NamedFields => "key/value pairs from arg 2".into(),
        }
    }
}

/// Finite evidence that can be forwarded without leaking lexical
/// variables or recursively embedding function types in the index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ArgumentKind {
    Int,
    Number,
    Text,
    Bool,
    Absent,
    Input(usize),
    Dynamic,
}

/// A row constraint on one positional argument of an unannotated sub.
/// None denotes invoking the value itself, rather than a named member.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Demand {
    pub source: Projection,
    pub call: Operation,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Projection {
    pub input: usize,
    pub steps: Vec<Step>,
    pub scalar: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Step {
    Field(String),
    Index(isize),
    Call(Operation),
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Operation {
    pub method: Option<String>,
    pub arguments: Vec<ArgumentKind>,
}
pub(crate) const LIMIT: usize = 8;

impl Projection {
    pub(crate) fn can_extend(&self) -> bool {
        self.steps.len() < LIMIT
    }
    pub(crate) fn then(mut self, next: &Self) -> Option<Self> {
        if self.steps.len() + next.steps.len() > LIMIT {
            return None;
        }
        self.scalar = next.scalar || self.scalar && next.steps.is_empty();
        self.steps.extend_from_slice(&next.steps);
        Some(self)
    }
}
impl Operation {
    fn label(&self) -> String {
        format!(
            "{}/{}",
            self.method.as_deref().unwrap_or("CALL"),
            self.arguments.len()
        )
    }
}
impl Projection {
    pub(crate) fn label(&self) -> String {
        let mut label = format!("arg {}", self.input + 1);
        for step in &self.steps {
            label.push_str(" -> ");
            label.push_str(&step.label());
        }
        label
    }
}
impl Step {
    fn label(&self) -> String {
        match self {
            Step::Index(i) => format!("[{i}]"),
            Step::Field(key) => format!("{{{key}}}"),
            Step::Call(c) => c.label(),
        }
    }
}
impl Demand {
    pub(crate) fn label(&self) -> String {
        self.source
            .steps
            .iter()
            .map(Step::label)
            .chain([self.call.label()])
            .collect::<Vec<_>>()
            .join(" -> ")
    }
}
