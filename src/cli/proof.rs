//! Project replay checks a supplied derivation without saturating the theory.
//! Source replay first reconstructs the obligations for the current files.
use kataron::{Workspace, rules::Proof};
use serde_json::json;
use std::path::{Path, PathBuf};

pub enum Action {
    Prove,
    Verify(PathBuf),
}
fn read_proof<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let meta = f.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
        return Err("expected proof file up to 16 MiB".into());
    }
    serde_json::from_reader(std::io::BufReader::new(f)).map_err(|e| e.to_string())
}
impl Action {
    pub fn project(&self, paths: &[&Path]) -> Result<u8, String> {
        match self {
            Self::Verify(path) => {
                let proofs: Vec<Proof> = read_proof(path)?;
                kataron_project::rules::verify(paths, &proofs)?;
                println!("{}", json!({"verified":proofs.len()}));
            }
            Self::Prove => {
                let proofs = kataron_project::rules::load(paths)?.proofs()?;
                if proofs.is_empty() {
                    return Err("no proof goals in the supplied theory".into());
                }
                println!(
                    "{}",
                    serde_json::to_string(&proofs).map_err(|e| e.to_string())?
                );
            }
        }
        Ok(0)
    }
    pub fn sources(&self, ws: &Workspace, strict: bool) -> Result<u8, String> {
        let reports = match self {
            Self::Verify(path) => ws.verify_sources(&read_proof(path)?)?,
            Self::Prove => ws.analyze(),
        };
        let mut certificates = kataron::Certificates::new();
        let mut count = 0;
        for (path, report) in reports {
            for issue in report.issues() {
                if issue.code != "Unchecked" || strict {
                    let (line, column) = ws.docs[&path].position(issue.span.start);
                    return Err(format!(
                        "{path}:{}:{} [{}] {}",
                        line + 1,
                        column + 1,
                        issue.code,
                        issue.message
                    ));
                }
            }
            count += report.evidence().len();
            certificates.insert(path, report.into_evidence());
        }
        if count == 0 {
            return Err("no source proof obligations".into());
        }
        if matches!(self, Self::Prove) {
            let text = serde_json::to_string(&certificates).map_err(|e| e.to_string())?;
            if text.len() >= 16 * 1024 * 1024 {
                return Err("proof export exceeds 16 MiB".into());
            }
            println!("{text}");
        } else {
            println!("{}", json!({"verified":count}));
        }
        Ok(0)
    }
}
