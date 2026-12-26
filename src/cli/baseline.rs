//! Compare individual diagnostics, never totals. One old occurrence can
//! account for at most one current occurrence, even in a different checkout.
use kataron::{Diagnostic, Document};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub(super) struct Finding {
    pub file: String,
    pub line: usize,
    pub column: usize,
    end_line: usize,
    end_column: usize,
    code: String,
    message: String,
}

impl Finding {
    pub fn unchecked(&self) -> bool {
        self.code == "Unchecked"
    }

    pub fn new(file: &str, doc: &Document, issue: &Diagnostic) -> Self {
        let (line, column) = doc.position(issue.span.start);
        let (end_line, end_column) = doc.position(issue.span.end);
        Self {
            file: file.into(),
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
}

pub(super) struct Baseline(HashMap<Finding, usize>);

impl Baseline {
    pub fn load(path: &Path, root: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let previous: Previous = serde_json::from_slice(&bytes)
            .map_err(|e| format!("invalid baseline {}: {e}", path.display()))?;
        if !previous.root.is_absolute() {
            return Err("invalid baseline: expected an absolute project root".into());
        }
        let mut counts = HashMap::new();
        for mut finding in previous.diagnostics {
            if let Ok(relative) = Path::new(&finding.file).strip_prefix(&previous.root) {
                finding.file = root.join(relative).to_string_lossy().into_owned();
            }
            *counts.entry(finding).or_default() += 1;
        }
        Ok(Self(counts))
    }

    pub fn take(&mut self, finding: &Finding) -> bool {
        let Some(count) = self.0.get_mut(finding).filter(|n| **n > 0) else {
            return false;
        };
        *count -= 1;
        true
    }
}
