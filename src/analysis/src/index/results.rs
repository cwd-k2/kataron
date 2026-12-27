//! Finite call and value summaries shared by workspace snapshots. A path
//! never contains syntax nodes, local bindings or a recursive type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ResultSource {
    Path(Projection),
    List(ListResult),
    NamedFields,
    DefinedIf(usize),
}
impl ResultSource {
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Path(path) => path.label(),
            Self::List(list) => list.label(),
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FieldKey {
    Literal(String),
    Input(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldRead {
    pub key: FieldKey,
    pub fallback: Option<crate::types::Ty>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldTest {
    Exists,
    Defined,
}

/// A literal return on one edge, with the opposite fact available only
/// to the remainder of this read. Guards are replayed in source order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldGuard {
    pub key: FieldKey,
    pub test: FieldTest,
    pub continues_if: bool,
    pub exit: crate::types::Ty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecordReads {
    pub guards: Vec<FieldGuard>,
    pub input: usize,
    pub fields: Vec<FieldRead>,
    pub arithmetic: bool,
    pub integral: bool,
}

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

/// Input in coordinates of the original call. Empty fallback is distinct
/// from a missing required array. A named tail starts after the invocant
/// and any other positional arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Input {
    Positional(usize),
    Named { start: usize, key: String },
}
impl Input {
    fn label(&self) -> String {
        match self {
            Self::Positional(i) => format!("arg {}", i + 1),
            Self::Named { start, key } => format!("{key} in pairs from arg {}", start + 1),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Arm<T = std::sync::Arc<[crate::types::Ty]>> {
    Count(usize),
    Values(T),
}

impl<T: AsRef<[crate::types::Ty]>> Arm<T> {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Count(n) => *n,
            Self::Values(xs) => xs.as_ref().len(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ListShape {
    Remaining(usize),
    Array {
        input: Input,
        or_empty: bool,
    },
    Choice {
        input: Input,
        defined: bool,
        yes: Arm,
        no: Arm,
    },
}

/// Length and value provenance are independent. A map can preserve
/// the input length while changing every element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Segment {
    Value(crate::types::Ty),
    Tail(usize),
    Spread(ListShape, crate::types::Ty),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListResult(pub std::sync::Arc<[Segment]>);

impl ListShape {
    fn label(&self) -> String {
        match self {
            ListShape::Remaining(start) => format!("args from {}", start + 1),
            ListShape::Array { input, or_empty } => format!(
                "length of {}{}",
                input.label(),
                if *or_empty { " or zero" } else { "" }
            ),
            ListShape::Choice {
                input,
                defined,
                yes,
                no,
            } => format!(
                "({} {} ? {} : {})",
                if *defined { "defined" } else { "truth of" },
                input.label(),
                yes.len(),
                no.len()
            ),
        }
    }
}

impl ListResult {
    fn label(&self) -> String {
        let parts = self
            .0
            .iter()
            .map(|part| match part {
                Segment::Value(_) => "1".into(),
                Segment::Tail(i) => format!("values from arg {}", i + 1),
                Segment::Spread(width, _) => width.label(),
            })
            .collect::<Vec<_>>();
        format!("list width {}", parts.join(" + "))
    }
}
