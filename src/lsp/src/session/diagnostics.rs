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

pub(super) fn manifest(
    c: &Connection,
    file: &Path,
    loaded: std::result::Result<Rules, String>,
) -> Result<Rules> {
    let mut issues = Vec::new();
    let rules = loaded.unwrap_or_else(|message| {
        let pos = json!({"line":0,"character":0});
        issues.push(json!({
            "source":"kataron", "code":"InvalidRules", "severity":1,
            "message":message, "range":{"start":pos,"end":pos}
        }));
        Rules::default()
    });
    publish(c, &uri(&file.to_string_lossy()), None, issues)?;
    Ok(rules)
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
