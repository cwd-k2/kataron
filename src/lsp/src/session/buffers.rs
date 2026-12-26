//! Apply versioned buffer edits atomically, including UTF-16 ranges.
use super::*;
use kataron_project::{interface_package, provider_imports};
impl Server {
    pub(super) fn update(&mut self, method: &str, p: &Json) -> Option<(String, bool)> {
        let td = &p["textDocument"];
        let file = path(td["uri"].as_str()?)?;
        let mut discover = self.manifest.is_none() || self.installed.affected(Path::new(&file));
        match method {
            "textDocument/didOpen" => {
                let doc = Document::new(td["text"].as_str()?.into());
                discover |= kataron::source::is_interface(&file)
                    || self.ws.docs.get(&file).map_or_else(
                        || provider_imports(&doc).next().is_some(),
                        |old| !provider_imports(old).eq(provider_imports(&doc)),
                    );
                self.ws.docs.insert(file.clone(), doc);
            }
            "textDocument/didChange" => {
                let v = td["version"].as_i64()?;
                let old = self.open.get(&file)?;
                if old.version >= v {
                    return None;
                }
                let mut draft = old.doc.clone();
                let doc = &mut draft;
                for change in p["contentChanges"].as_array()? {
                    let text = change["text"].as_str()?;
                    if let Some(r) = change.get("range") {
                        let start = offset(doc, &r["start"])?;
                        let end = offset(doc, &r["end"])?;
                        if start > end {
                            return None;
                        }
                        doc.replace(start..end, text);
                    } else {
                        *doc = Document::new(text.into())
                    }
                }
                // Ordinary body edits do not change the lookup paths.
                discover |= !self.ws.docs.contains_key(&file);
                let old = &old.doc;
                discover |= !provider_imports(old).eq(provider_imports(&draft))
                    || kataron::source::is_interface(&file)
                        && interface_package(old) != interface_package(&draft);
                self.ws.docs.insert(file.clone(), draft);
            }
            "textDocument/didClose" => {
                self.open.remove(&file);
                discover |= kataron::source::is_interface(&file)
                    || self
                        .ws
                        .docs
                        .get(&file)
                        .is_some_and(|d| provider_imports(d).next().is_some());
                if let Ok(doc) = kataron_project::read_document(Path::new(&file)) {
                    discover |= provider_imports(&doc).next().is_some();
                    self.ws.docs.insert(file.clone(), doc);
                } else {
                    self.ws.docs.remove(&file);
                }
                return Some((file, discover));
            }
            "textDocument/didSave" => return Some((file, discover)),
            _ => return None,
        }
        self.open.insert(
            file.clone(),
            Buffer {
                version: td["version"].as_i64().unwrap_or(0),
                doc: self.ws.docs[&file].clone(),
            },
        );
        Some((file, discover))
    }
}
