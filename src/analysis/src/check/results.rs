//! Return evidence for one function or block, including Perl calling context.
use super::*;

#[derive(Default, Clone)]
pub(super) struct Results {
    returns: Vec<Ty>,
    scalar_exit: Option<Ty>,
    pub(super) digits: Option<bool>,
    pub(super) contextual: bool,
    pub(super) expected: Option<Ty>,
    pub(super) path: Option<index::Projection>,
    pub(super) class: Option<index::Instance>,
}

impl Results {
    // A bare return has no list slots. Specialize only when the entry
    // guard is the sole nullable exit and the other exits are scalars.
    pub(super) fn defined_after_guard(&self) -> bool {
        matches!(self.returns.as_slice(), [Undef, rest @ ..]
            if !rest.is_empty() && rest.iter().all(|t| *t == Never || t.definitely_defined()))
    }

    // Retain only facts shared by all reachable return sites.
    pub(super) fn record(
        &mut self,
        ty: &Ty,
        path: Option<index::Projection>,
        class: Option<index::Instance>,
        digits: Option<bool>,
    ) {
        let first = self.returns.iter().all(|t| *t == Never);
        self.returns.push(ty.clone());
        if *ty == Never {
            return;
        }
        if let Some(digits) = digits {
            self.digits = Some(self.digits.unwrap_or(true) && digits);
        }
        if first {
            self.path = path;
            self.class = class;
        } else {
            if self.path != path {
                self.path = None;
            }
            if self.class != class {
                self.class = None;
            }
        }
    }

    pub(super) fn count(&self) -> usize {
        self.returns.len()
    }
    pub(super) fn has_scalar_exit(&self) -> bool {
        self.scalar_exit.is_some()
    }
    pub(super) fn separate_scalar_exit(&mut self, start: usize) {
        if self.returns.len() == start + 1 {
            let value = self.returns.pop().unwrap();
            self.scalar_exit = Some(self.scalar_exit.take().unwrap_or(Never).join(value));
        }
    }

    // A wantarray arm owns every early return since the branch marker.
    pub(super) fn finish_arm(&mut self, start: usize, tail: Ty, project: fn(Ty) -> Ty) -> Ty {
        self.returns
            .drain(start..)
            .map(project)
            .fold(tail, Ty::join)
    }

    pub(super) fn push_contextual(&mut self, result: Ty) {
        self.returns.push(result);
        self.class = None;
        self.path = None;
    }

    pub(super) fn join_tail(&self, tail: Ty) -> Ty {
        let result = self.returns.iter().cloned().fold(tail, Ty::join);
        match &self.scalar_exit {
            Some(scalar) => builtins::contexts(scalar.clone(), lists::return_list(result)),
            None => result,
        }
    }
}

impl Check<'_> {
    // A list is flattened at the boundary. Checking its elements does not
    // grant write access to an array reference owned by the callee.
    pub(super) fn check_context_result(&mut self, at: Expr<'_>, expected: &Ty, actual: Ty) {
        let Context(scalar, list) = expected else {
            unreachable!()
        };
        let (one, many) = match actual {
            Never => return,
            Union(arms) => {
                for arm in arms {
                    self.check_context_result(at, expected, arm);
                }
                return;
            }
            Context(s, l) => (lists::scalar_projection(*s), lists::list_projection(*l)),
            Tuple(items) => (items.last().cloned().unwrap_or(Undef), Tuple(items)),
            Unknown => (Unknown, Unknown),
            other => (other.clone(), Tuple(vec![other])),
        };
        self.expect(at, scalar, &one, "scalar return");
        self.check_list_result(at, list, many);
    }

    fn check_list_result(&mut self, at: Expr<'_>, expected: &Ty, actual: Ty) {
        match (expected, actual) {
            (_, Never) => {}
            (_, Union(arms)) => {
                for arm in arms {
                    self.check_list_result(at, expected, arm);
                }
            }
            (Array(want), Array(got)) => self.expect(at, want, &got, "list element"),
            (Array(want), Tuple(items)) => {
                for item in items {
                    self.expect(at, want, &item, "list element");
                }
            }
            (Array(want), got) => self.expect(at, want, &got, "list element"),
            (Tuple(_), Array(_) | Unknown) => self.expect(at, expected, &Unknown, "list return"),
            (Tuple(_), got @ Tuple(_)) => self.expect(at, expected, &got, "list return"),
            (Tuple(_), got) => self.expect(at, expected, &Tuple(vec![got]), "list return"),
            _ => unreachable!("a list result is an array or tuple"),
        }
    }
}
