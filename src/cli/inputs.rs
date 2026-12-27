//! Build the batch inputs in stages. A root participates in discovery but
//! never replaces the explicitly selected executable file. Theory replay
//! needs manifest paths without running the rule solver.
use super::Options;
use kataron::Workspace;
use kataron_project::rules::{self, MANIFEST};
use std::path::{Path, PathBuf};

pub(super) struct Inputs<'a> {
    opts: &'a Options,
    workspace: Workspace,
    manifest: Option<PathBuf>,
    pub base: &'a Path,
}

impl<'a> Inputs<'a> {
    pub fn prepare(opts: &'a Options) -> Result<Self, String> {
        let mut workspace = Workspace::default();
        if let Some(input) = &opts.perl_ops {
            let bytes = std::fs::read(input).map_err(|e| format!("{input}: {e}"))?;
            workspace.load_perl_ops(&bytes)?;
        }
        let base = opts.root.as_deref().unwrap_or(Path::new("."));
        let path = base.join(MANIFEST);
        let exists = !opts.no_project_rules && path.try_exists().map_err(|e| e.to_string())?;
        Ok(Self {
            opts,
            workspace,
            base,
            manifest: exists.then_some(path),
        })
    }

    pub fn manifests(&self) -> Vec<&Path> {
        self.opts
            .rule_paths
            .iter()
            .chain(&self.manifest)
            .map(PathBuf::as_path)
            .collect()
    }

    pub fn has_sources(&self) -> bool {
        self.opts.root.is_some() || !self.opts.paths.is_empty() || self.opts.stdin
    }

    pub fn entry(&self) -> String {
        self.opts
            .paths
            .iter()
            .find(|p| p.is_file())
            .and_then(|p| p.canonicalize().ok())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "<stdin>".into())
    }

    pub fn load(mut self) -> Result<Workspace, String> {
        let opts = self.opts;
        let rules = rules::load(&self.manifests())?;
        let default = (!self.has_sources()).then_some(self.base);
        let ws = &mut self.workspace;
        ws.set_rules(rules);
        let paths = opts.root.iter().chain(&opts.paths).map(PathBuf::as_path);
        for path in paths.chain(default) {
            if opts.runtime_only && path.is_file() {
                path.canonicalize()
                    .and_then(|file| kataron_project::read_file(ws, &file))
            } else {
                kataron_project::load(ws, path)
            }
            .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        if opts.stdin {
            ws.insert(
                "<stdin>",
                std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?,
            );
        }
        if !opts.runtime_only {
            kataron_project::resolve_imports(ws, &opts.include, self.base)
                .map_err(|e| e.to_string())?;
        }
        Ok(self.workspace)
    }
}
