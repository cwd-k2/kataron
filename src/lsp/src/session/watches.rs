//! Workspace globs miss external Perl include directories. Register only
//! literal import candidates with clients supporting relative patterns.
use super::*;
use lsp_server::{Request, RequestId};
use std::{collections::BTreeSet, path::PathBuf};

const METHOD: &str = "workspace/didChangeWatchedFiles";

#[derive(Default)]
pub(crate) struct Watches {
    published_error: Option<String>,
    enabled: bool,
    paths: BTreeSet<PathBuf>,
    serial: i32,
    registration: Option<i32>,
    pending: BTreeSet<RequestId>,
}

impl Watches {
    pub(super) fn new(caps: &Json) -> Self {
        let watch = &caps["workspace"]["didChangeWatchedFiles"];
        Self {
            enabled: watch["dynamicRegistration"] == true
                && watch["relativePatternSupport"] == true,
            ..Self::default()
        }
    }

    pub(crate) fn acknowledge(&mut self, r: Response) {
        if self.pending.remove(&r.id)
            && let Some(e) = r.error
        {
            eprintln!("kataron lsp: file watcher registration: {}", e.message);
        }
    }

    fn send(&mut self, c: &Connection, method: &str, params: Json) -> Result<()> {
        self.serial += 1;
        let id = RequestId::from(format!("kataron-watch-{}", self.serial));
        self.pending.insert(id.clone());
        c.sender
            .send(Request::new(id, method.into(), params).into())?;
        Ok(())
    }
}

fn pattern(path: &Path) -> Option<Json> {
    let base = path.ancestors().skip(1).find(|p| p.is_dir())?;
    let rel = path.strip_prefix(base).ok()?;
    let mut parts = Vec::new();
    for part in rel {
        let name = part.to_str()?;
        if name.contains(['*', '?', '[', ']', '{', '}', '\\']) {
            return None;
        }
        parts.push(name);
    }
    Some(json!({"globPattern":{"baseUri":uri(base.to_str()?),"pattern":parts.join("/")}}))
}

impl Server {
    pub(crate) fn sync_watches(&mut self, c: &Connection) -> Result<()> {
        let watch = &mut self.watches;
        if watch.published_error != self.interface_error {
            if let Some(root) = self.manifest.as_deref().and_then(Path::parent) {
                let lock = root.join(kataron_project::LOCK);
                let pos = json!({"line":0,"character":0});
                let issues = self
                    .interface_error
                    .iter()
                    .map(|message| {
                        json!({
                            "source":"kataron","code":"InvalidInterface","severity":1,
                            "message":message,"range":{"start":pos,"end":pos}
                        })
                    })
                    .collect();
                diagnostics::publish(c, &uri(&lock.to_string_lossy()), None, issues)?;
            }
            watch.published_error.clone_from(&self.interface_error);
        }
        if !watch.enabled || watch.paths == *self.installed.candidates() {
            return Ok(());
        }
        let old = watch.serial;
        let previous = watch.registration.take();
        let next = self.installed.candidates();
        if !next.is_empty() {
            let watchers: Vec<_> = next.iter().filter_map(|p| pattern(p)).collect();
            watch.send(
                c,
                "client/registerCapability",
                json!({"registrations":[{
                    "id":format!("providers-{}",old+1),"method":METHOD,
                    "registerOptions":{"watchers":watchers}
                }]}),
            )?;
            watch.registration = Some(watch.serial);
        }
        if let Some(previous) = previous {
            // The spelling unregistrations uses the original LSP wire typo.
            watch.send(
                c,
                "client/unregisterCapability",
                json!({"unregisterations":[{
                    "id":format!("providers-{previous}"),"method":METHOD
                }]}),
            )?;
        }
        watch.paths = next.clone();
        Ok(())
    }
}
