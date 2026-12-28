//! Static names follow source order. Keep a single working map per package
//! and undo only the bindings introduced by a block when traversal leaves it.
use super::*;
use crate::{Span, syntax::Header, types::Ty};
use std::borrow::Cow;

struct Change {
    end: usize,
    name: String,
    previous: Option<Definition>,
}

pub(super) struct Frame<'a> {
    pub vars: &'a [String],
    pub end: usize,
    changes: &'a mut Vec<Change>,
    locals: &'a mut Locals,
}
impl Frame<'_> {
    pub fn record(self, span: &Span, name: &str, body: &Ty, previous: Option<Definition>) {
        self.locals
            .0
            .entry(name.into())
            .or_default()
            .push((span.start..self.end, body.clone()));
        self.changes.push(Change {
            end: self.end,
            name: name.into(),
            previous,
        });
    }

    pub fn contains(&self, name: &str) -> bool {
        self.changes
            .iter()
            .rev()
            .take_while(|c| c.end == self.end)
            .any(|c| c.name == name)
    }
}

#[derive(Clone, Default)]
pub(super) struct Locals(BTreeMap<String, Vec<(Span, Ty)>>);
impl Locals {
    pub fn body(&self, name: &str, at: usize) -> Option<&Ty> {
        self.0
            .get(name)?
            .iter()
            .rev()
            .find(|(r, _)| r.contains(&at))
            .map(|(_, ty)| ty)
    }
}

pub(super) struct Environment<'a> {
    names: Cow<'a, Names>,
    changes: Vec<Change>,
}

impl<'a> Environment<'a> {
    pub fn new(names: &'a Names) -> Self {
        Self {
            names: Cow::Borrowed(names),
            changes: vec![],
        }
    }

    pub fn names(&self) -> &Names {
        &self.names
    }

    pub fn leave_before(&mut self, at: usize) {
        while self.changes.last().is_some_and(|c| c.end <= at) {
            let c = self.changes.pop().unwrap();
            if let Some(old) = c.previous {
                self.names.to_mut().insert(c.name, old);
            } else {
                self.names.to_mut().remove(&c.name);
            }
        }
    }

    pub fn define(
        &mut self,
        path: &str,
        (span, text, h): (&Span, &str, &Header),
        (vars, end): (&[String], usize),
        locals: &mut Locals,
        out: &mut Report,
    ) {
        let frame = Frame {
            vars,
            end,
            changes: &mut self.changes,
            locals,
        };
        if let Err(e) = contract::collect(
            path,
            contract::Site::Local(frame),
            span,
            text,
            h,
            self.names.to_mut(),
            out,
        ) {
            out.emit(span.clone(), "InvalidType", e);
        }
    }
}
