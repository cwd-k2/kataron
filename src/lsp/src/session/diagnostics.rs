//! Protocol output is derived only from a completed snapshot.
use super::*;

pub(super) fn publish(
    c: &Connection,
    uri: &str,
    version: Option<i64>,
    issues: Vec<Json>,
) -> Result<()> {
    let mut params = json!({"uri":uri,"diagnostics":issues});
    if let Some(v) = version {
        params["version"] = json!(v);
    }
    c.sender
        .send(Notification::new("textDocument/publishDiagnostics".into(), params).into())?;
    Ok(())
}

// A project-level error has no document range. Publishing an empty
// list clears a previous error at the same URI.
fn project_issue(c: &Connection, file: &Path, code: &str, error: Option<&str>) -> Result<()> {
    let pos = json!({"line":0,"character":0});
    let issues = error
        .into_iter()
        .map(|message| {
            json!({
                "source":"kataron", "code":code, "severity":1,
                "message":message, "range":{"start":pos,"end":pos}
            })
        })
        .collect();
    publish(c, &uri(&file.to_string_lossy()), None, issues)
}

pub(super) fn manifest(c: &Connection, file: &Path, error: Option<&str>) -> Result<()> {
    project_issue(c, file, "InvalidRules", error)
}

#[derive(Default)]
pub(crate) struct InterfaceStatus {
    error: Option<String>,
    changed: bool,
}

impl InterfaceStatus {
    pub(super) fn update(&mut self, error: Option<String>) {
        self.changed |= self.error != error;
        self.error = error;
    }

    pub(super) fn publish(&mut self, c: &Connection, root: Option<&Path>) -> Result<()> {
        if self.changed
            && let Some(dir) = root
        {
            project_issue(
                c,
                &dir.join(kataron_project::LOCK),
                "InvalidInterface",
                self.error.as_deref(),
            )?;
        }
        self.changed = false;
        Ok(())
    }
}

fn render(snapshot: &Snapshot, file: &str) -> Vec<Json> {
    let docs = &snapshot.workspace().docs;
    let Some(report) = snapshot.reports().get(file) else {
        return vec![];
    };
    report
        .issues()
        .iter()
        .map(|d| {
            let mut diagnostic = json!({
                "source":"kataron","code":d.code,"message":d.message,
                "severity":if d.code=="Unchecked"{4}else{1},
                "range":range(&docs[file],&d.span)
            });
            if let Some(origin) = report.origin(d)
                && let Some(source) = docs.get(&origin.def.file)
            {
                diagnostic["relatedInformation"] = json!([{
                    "location":{"uri":uri(&origin.def.file),"range":range(source,&origin.def.span)},
                    "message":format!("{}: {}",origin.name,origin.notation())
                }]);
            }
            diagnostic
        })
        .collect()
}
impl Server {
    pub(super) fn publish_open(&self, c: &Connection, only: Option<&str>) -> Result<()> {
        for (file, buffer) in &self.open {
            if only.is_none_or(|name| name == file) {
                publish(
                    c,
                    &uri(file),
                    Some(buffer.version),
                    render(&self.analysis, file),
                )?;
            }
        }
        Ok(())
    }
}
