//! Project-local release selection by exact pin or disjoint compatibility intervals. Never load the distribution or
//! search the network. File names are derived from validated components.
use crate::version::Version;
use kataron::source::module_name;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

pub const LOCK: &str = "kataron.interfaces.lock";

#[derive(Default)]
pub(super) struct Pins(BTreeMap<String, Vec<Release>>);

struct Release {
    path: PathBuf,
    dist: String,
    release: String,
    range: Option<(Version, Version)>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Selection {
    pub distribution: String,
    pub release: String,
    pub interface: PathBuf,
    pub implementation: Option<(PathBuf, String)>,
}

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
        let mut pins = BTreeMap::<String, Vec<Release>>::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            let error = |reason: &str| invalid(format!("{LOCK}:{}: {reason}", i + 1));
            let parts: Vec<_> = line.split_whitespace().collect();
            let [module, dist, version, bounds @ ..] = parts.as_slice() else {
                return Err(error("expected module distribution version"));
            };
            if !module_name(module)
                || !dist.starts_with(|c: char| c.is_ascii_alphanumeric())
                || !dist
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                || Version::parse(version).is_none()
            {
                return Err(error("invalid module, distribution or version"));
            }
            let range = match bounds {
                [] => None,
                [min, max] => {
                    let low =
                        Version::parse(min).ok_or_else(|| error("invalid minimum version"))?;
                    let high =
                        Version::parse(max).ok_or_else(|| error("invalid maximum version"))?;
                    if low >= high {
                        return Err(error("empty compatibility interval"));
                    }
                    Some((low, high))
                }
                _ => return Err(error("expected both minimum and exclusive maximum")),
            };
            if range.is_none()
                && releases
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
            let choices = pins.entry((*module).to_owned()).or_default();
            if choices
                .first()
                .is_some_and(|old| old.dist != *dist || old.range.is_none() || range.is_none())
            {
                return Err(error(&format!("duplicate entry for {module}")));
            }
            choices.push(Release {
                path,
                range,
                dist: (*dist).to_owned(),
                release: (*version).to_owned(),
            });
        }
        for (name, choices) in &mut pins {
            choices.sort_by(|a, b| a.range.cmp(&b.range));
            for pair in choices.windows(2) {
                if let (Some((_, end)), Some((start, _))) = (&pair[0].range, &pair[1].range)
                    && end > start
                {
                    return Err(invalid(format!("{LOCK}: overlapping releases for {name}")));
                }
            }
        }
        Ok(Self(pins))
    }

    pub fn resolve(
        &self,
        module: &str,
        find: impl FnOnce() -> io::Result<(PathBuf, String, Version)>,
    ) -> io::Result<Option<Selection>> {
        let Some(choices) = self.0.get(module) else {
            return Ok(None);
        };
        let (selected, implementation) = if choices[0].range.is_some() {
            let (path, raw, version) = find()?;
            let selected = choices
                .iter()
                .find(|c| {
                    c.range
                        .as_ref()
                        .is_some_and(|(low, high)| low <= &version && &version < high)
                })
                .ok_or_else(|| {
                    invalid(format!(
                        "{}: no compatible interface for {module} {raw}",
                        path.display()
                    ))
                })?;
            (selected, Some((path, raw)))
        } else {
            (&choices[0], None)
        };
        Ok(Some(Selection {
            distribution: selected.dist.clone(),
            release: selected.release.clone(),
            interface: selected.path.clone(),
            implementation,
        }))
    }
}
