//! Compare individual diagnostics, never totals. One old occurrence can
//! account for at most one current occurrence, even in a different checkout.
use kataron::{Diagnostic, Document};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// Only independent, unique statements can move. Identical statements
/// cannot be distinguished, so retain their absolute coordinates.
#[derive(Clone, Deserialize, Serialize, PartialEq, Eq, Hash)]
struct Anchor {
    statement: String,
    start: usize,
    end: usize,
    unique: bool,
}

pub(super) struct Statements {
    spans: Vec<(std::ops::Range<usize>, String)>,
    counts: HashMap<String, usize>,
}

impl Statements {
    pub fn index(doc: &Document) -> Self {
        let mut counts = HashMap::new();
        let mut spans = Vec::new();
        for (package, stmt) in doc.root().module_items() {
            // module_items also returns the enclosing package statement.
            if stmt.kind() == "package_statement" {
                continue;
            }
            let span = stmt.span();
            let mut hash = Sha256::new();
            hash.update(package);
            hash.update([0]);
            hash.update(&doc.text.as_bytes()[span.clone()]);
            let digest = format!("{:x}", hash.finalize());
            *counts.entry(digest.clone()).or_default() += 1;
            spans.push((span, digest));
        }
        Self { spans, counts }
    }

    fn anchor(&self, issue: &Diagnostic) -> Option<Anchor> {
        let pos = self
            .spans
            .partition_point(|(span, _)| span.start <= issue.span.start);
        let (span, digest) = self.spans.get(pos.checked_sub(1)?)?;
        if issue.span.end > span.end || issue.span.is_empty() {
            return None;
        }
        Some(Anchor {
            statement: digest.clone(),
            start: issue.span.start - span.start,
            end: issue.span.end - span.start,
            unique: self.counts[digest] == 1,
        })
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub(super) struct Finding {
    pub file: String,
    pub line: usize,
    pub column: usize,
    end_line: usize,
    end_column: usize,
    code: String,
    message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    anchor: Option<Anchor>,
}

impl Finding {
    fn key(mut self) -> Self {
        if self.anchor.as_ref().is_some_and(|a| a.unique) {
            self.line = 0;
            self.column = 0;
            self.end_line = 0;
            self.end_column = 0;
        }
        self
    }

    pub fn unchecked(&self) -> bool {
        self.code == "Unchecked"
    }

    pub fn new(
        file: &str,
        doc: &Document,
        issue: &Diagnostic,
        statements: Option<&Statements>,
    ) -> Self {
        let (line, column) = doc.position(issue.span.start);
        let (end_line, end_column) = doc.position(issue.span.end);
        Self {
            file: file.into(),
            anchor: statements.and_then(|s| s.anchor(issue)),
            line: line + 1,
            column: column + 1,
            end_line: end_line + 1,
            end_column: end_column + 1,
            code: issue.code.into(),
            message: issue.message.clone(),
        }
    }
}

#[derive(Deserialize)]
struct Previous {
    root: PathBuf,
    diagnostics: Vec<Finding>,
    #[serde(default, rename = "baselineMoves")]
    moves: bool,
}

pub(super) struct Baseline(HashMap<Finding, usize>);

impl Baseline {
    pub fn load(path: &Path, root: &Path, moves: bool) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let previous: Previous = serde_json::from_slice(&bytes)
            .map_err(|e| format!("invalid baseline {}: {e}", path.display()))?;
        if moves && !previous.moves {
            return Err("record the baseline with --baseline-moves --json first".into());
        }
        if !previous.root.is_absolute() {
            return Err("invalid baseline: expected an absolute project root".into());
        }
        let mut counts = HashMap::new();
        for mut finding in previous.diagnostics {
            if let Ok(relative) = Path::new(&finding.file).strip_prefix(&previous.root) {
                finding.file = root.join(relative).to_string_lossy().into_owned();
            }
            if !moves {
                finding.anchor = None;
            }
            *counts.entry(finding.key()).or_default() += 1;
        }
        Ok(Self(counts))
    }

    pub fn take(&mut self, finding: &Finding) -> bool {
        let key = if finding.anchor.as_ref().is_some_and(|a| a.unique) {
            Cow::Owned(finding.clone().key())
        } else {
            Cow::Borrowed(finding)
        };
        let Some(count) = self.0.get_mut(key.as_ref()).filter(|n| **n > 0) else {
            return false;
        };
        *count -= 1;
        true
    }
}
