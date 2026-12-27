//! Bounded static module and cache reads. Replay does not run proof search.
use kataron::rules::{LIMIT, Proof, Rules};
use std::{fs, io::Read, path::Path};
pub const MODULE: &str = "kataron.rules.pt";

pub fn discover(base: &Path) -> Result<Option<std::path::PathBuf>, String> {
    for name in [MODULE, MANIFEST] {
        let file = base.join(name);
        if file.try_exists().map_err(|e| e.to_string())? {
            return Ok(Some(file));
        }
    }
    Ok(None)
}

pub const MANIFEST: &str = "kataron.rules.json";

pub fn load(paths: &[&Path]) -> Result<Rules, String> {
    Rules::parse(read(paths)?.iter().map(Vec::as_slice))
}
pub fn verify(paths: &[&Path], proofs: &[Proof]) -> Result<(), String> {
    Rules::replay(read(paths)?.iter().map(Vec::as_slice), proofs)
}
fn read(paths: &[&Path]) -> Result<Vec<Vec<u8>>, String> {
    let mut sources = vec![];
    let mut total = 0;
    for path in paths {
        if !path.is_file() {
            return Err(format!(
                "{}: expected a regular rule manifest",
                path.display()
            ));
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        total += bytes.len();
        if total > LIMIT as usize {
            return Err("rule manifests exceed 1 MiB".into());
        }
        sources.push(bytes);
    }
    Ok(sources)
}
