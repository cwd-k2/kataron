//! Strictness affects enforcement only. Resolve selectors against the whole
//! solved workspace so an omitted or renamed target cannot silently pass CI.
use super::baseline::{Baseline, Finding};
use kataron::{Span, workspace::Checked};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct Selection {
    pub paths: Vec<PathBuf>,
    pub subs: BTreeSet<String>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty() && self.subs.is_empty()
    }
}

#[derive(PartialEq, Eq)]
pub(super) enum Outcome {
    Error,
    Hint,
    Existing,
}

pub(super) struct Policy {
    strict: bool,
    files: BTreeSet<String>,
    bodies: BTreeMap<String, Vec<Span>>,
    baseline: Option<Baseline>,
}

impl Policy {
    pub fn new(strict: bool, baseline: Option<Baseline>) -> Self {
        Self {
            strict,
            files: BTreeSet::new(),
            bodies: BTreeMap::new(),
            baseline,
        }
    }

    pub fn select(&mut self, checked: &Checked<'_>, selection: Selection) -> Result<(), String> {
        for path in selection.paths {
            let target = path
                .canonicalize()
                .map_err(|e| format!("--strict-path {}: {e}", path.display()))?;
            let mut matches = checked
                .docs
                .keys()
                .filter(|file| Path::new(file).starts_with(&target))
                .peekable();
            if matches.peek().is_none() {
                return Err(format!(
                    "--strict-path {} matches no loaded sources",
                    path.display()
                ));
            }
            self.files.extend(matches.cloned());
        }
        if !selection.subs.is_empty() {
            let mut found = BTreeSet::new();
            for (file, name, span) in checked.definitions() {
                if selection.subs.contains(&name) {
                    found.insert(name);
                    self.bodies.entry(file.into()).or_default().push(span);
                }
            }
            if let Some(name) = selection.subs.difference(&found).next() {
                return Err(format!(
                    "--strict-sub {name} matches no loaded subroutine body"
                ));
            }
        }
        Ok(())
    }

    pub fn classify(&mut self, finding: &Finding, offset: usize, complete: bool) -> Outcome {
        let file = &finding.file;
        let selected = self.strict
            || self.files.contains(file)
            || self
                .bodies
                .get(file)
                .is_some_and(|spans| spans.iter().any(|s| s.contains(&offset)));
        // Non-convergence is reported at file start, outside any named body.
        let require_complete =
            self.baseline.is_some() || !self.files.is_empty() || !self.bodies.is_empty();
        if selected || (!complete && require_complete) {
            return Outcome::Error;
        }
        if let Some(baseline) = &mut self.baseline {
            return if baseline.take(finding) {
                Outcome::Existing
            } else {
                Outcome::Error
            };
        }
        if finding.unchecked() {
            Outcome::Hint
        } else {
            Outcome::Error
        }
    }
}
