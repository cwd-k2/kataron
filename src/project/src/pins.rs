//! Project-local, exact release selection. Never load the distribution or
//! search the network. File names are derived from validated components.
use kataron::source::module_name;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

pub const LOCK: &str = "kataron.interfaces.lock";

#[derive(Default)]
pub(super) struct Pins(BTreeMap<String, PathBuf>);

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

impl Pins {
    pub fn read(base: &Path) -> io::Result<Self> {
        let file = base.join(LOCK);
        if !file.try_exists()? {
            return Ok(Self::default());
        }
        let root = base.canonicalize()?;
        if file.canonicalize()? != root.join(LOCK) || !file.is_file() {
            return Err(invalid(format!("invalid {LOCK}")));
        }
        let mut text = String::new();
        const LIMIT: u64 = 1024 * 1024;
        fs::File::open(file)?
            .take(LIMIT + 1)
            .read_to_string(&mut text)?;
        if text.len() as u64 > LIMIT {
            return Err(invalid(format!("{LOCK} exceeds 1 MiB")));
        }
        let mut releases = BTreeMap::new();
        let mut pins = BTreeMap::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            let error = |reason: &str| invalid(format!("{LOCK}:{}: {reason}", i + 1));
            let parts: Vec<_> = line.split_whitespace().collect();
            let [module, dist, version] = parts.as_slice() else {
                return Err(error("expected module distribution version"));
            };
            if !module_name(module)
                || !dist.starts_with(|c: char| c.is_ascii_alphanumeric())
                || !dist
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                || !version
                    .strip_prefix('v')
                    .unwrap_or(version)
                    .split(['.', '_'])
                    .all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))
            {
                return Err(error("invalid module, distribution or version"));
            }
            if releases
                .insert(*dist, *version)
                .is_some_and(|prev| prev != *version)
            {
                return Err(error(&format!("conflicting releases of {dist}")));
            }
            let path = root
                .join(".kataron/interfaces")
                .join(dist)
                .join(version)
                .join(module.replace("::", "/"))
                .with_extension("pt");
            if pins.insert((*module).to_owned(), path).is_some() {
                return Err(error(&format!("duplicate entry for {module}")));
            }
        }
        Ok(Self(pins))
    }

    pub fn resolve(&self, module: &str) -> io::Result<Option<&Path>> {
        let Some(path) = self.0.get(module) else {
            return Ok(None);
        };
        if !path.is_file() || path.canonicalize()? != *path {
            return Err(invalid(format!(
                "missing or unsafe pinned interface for {module}: {}",
                path.display()
            )));
        }
        Ok(Some(path))
    }
}
