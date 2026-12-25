//! Translate semantic locations and validated edits to LSP.
use super::*;
use kataron_editor::navigation::{Navigation, Target};

impl Server {
    pub(super) fn navigation(
        &self,
        file: &str,
        at: usize,
        method: &str,
        p: &Json,
    ) -> std::result::Result<Json, (i32, &'static str)> {
        let nav = Navigation {
            workspace: &self.ws,
            reports: &self.analysis.reports,
        };
        let Some(target) = nav.target(file, at) else {
            return Ok(Json::Null);
        };
        let location = |loc: &kataron::Location| json!({"uri":uri(&loc.file),"range":range(&self.ws.docs[&loc.file],&loc.span)});
        match method {
            "textDocument/definition" => Ok(match target {
                Target::Binding(s) => location(&s.def),
                Target::Field(g) => Json::Array(
                    g.sites
                        .iter()
                        .filter(|s| s.declaration)
                        .map(|s| location(&s.location))
                        .collect(),
                ),
            }),
            "textDocument/references" => {
                let refs = nav.references(target, p["context"]["includeDeclaration"] == true);
                Ok(Json::Array(refs.iter().map(location).collect()))
            }
            "textDocument/rename" => {
                let name = p["newName"].as_str().unwrap_or_default();
                let edits = nav
                    .rename(target, name, |path| self.installed.contains(path))
                    .map_err(|e| (-32602, e))?;
                let mut changes: BTreeMap<String, Vec<Json>> = BTreeMap::new();
                for edit in edits {
                    let loc = edit.location;
                    changes.entry(uri(&loc.file)).or_default().push(json!({"range":range(&self.ws.docs[&loc.file],&loc.span),"newText":edit.text}));
                }
                Ok(json!({"changes":changes}))
            }
            _ => Err((-32601, "unsupported request")),
        }
    }
}
