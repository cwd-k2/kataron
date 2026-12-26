//! Return evidence for one function or block, including Perl calling context.
use super::*;

#[derive(Default, Clone)]
pub(super) struct Results {
    returns: Vec<Ty>,
    scalar_exit: Option<Ty>,
    pub(super) digits: Option<bool>,
    pub(super) expected: Option<Ty>,
    pub(super) path: Option<index::Projection>,
    pub(super) class: Option<index::Instance>,
}

impl Results {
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
            Some(scalar) => builtins::contexts(scalar.clone(), result),
            None => result,
        }
    }
}
