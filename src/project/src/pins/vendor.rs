//! Copy only named declarations. The lock stays under project control and
//! an existing release can never be overwritten by a catalog refresh.
use super::*;
use std::io::Write;

pub fn vendor_interfaces(base: &Path, catalog: &Path) -> io::Result<usize> {
    let base = base.canonicalize()?;
    let catalog = catalog.canonicalize()?;
    let pins = Pins::read(&base)?;
    if pins.0.is_empty() {
        return Err(invalid(format!("missing or empty {LOCK}")));
    }
    let mut paths = BTreeMap::new();
    for (name, releases) in pins.0 {
        for release in releases {
            let Some(hash) = release.sha256 else {
                return Err(invalid(format!("missing sha256 for {name}")));
            };
            if paths
                .insert(release.path, (name.clone(), hash.clone()))
                .is_some_and(|(_, h)| h != hash)
            {
                return Err(invalid(format!("conflicting hashes for {name}")));
            }
        }
    }
    for (dest, (name, hash)) in &paths {
        let relative = dest
            .strip_prefix(base.join(".kataron/interfaces"))
            .map_err(|e| invalid(e.to_string()))?;
        let source = catalog.join(relative);
        let doc = read_interface(&source)?;
        verify(&source, &doc, Some(hash))?;
        if crate::interface_package(&doc) != Some(name)
            || !kataron::workspace::validate_interface(&doc)
                .issues()
                .is_empty()
        {
            return Err(invalid(format!(
                "{}: invalid interface for {name}",
                source.display()
            )));
        }
        if dest.try_exists()? {
            verify(dest, &read_interface(dest)?, Some(hash))?;
        } else {
            publish(&base, dest, doc.text.as_bytes())?;
        }
    }
    Ok(paths.len())
}

fn publish(base: &Path, path: &Path, data: &[u8]) -> io::Result<()> {
    let mut dir = base.to_owned();
    for part in path
        .parent()
        .unwrap()
        .strip_prefix(base)
        .map_err(|e| invalid(e.to_string()))?
    {
        dir.push(part);
        if !dir.try_exists()? {
            fs::create_dir(&dir)?;
        }
        if dir.canonicalize()? != dir {
            return Err(invalid(format!("unsafe destination {}", dir.display())));
        }
    }
    // Link a completed file without replacing a concurrent publisher.
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut out = fs::File::create_new(&tmp)?;
    let result = (|| {
        out.write_all(data)?;
        out.sync_all()?;
        drop(out);
        fs::hard_link(&tmp, path)
    })();
    let cleanup = fs::remove_file(tmp);
    result.and(cleanup)
}
