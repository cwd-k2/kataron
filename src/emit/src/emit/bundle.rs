//! Package a program and its local modules, including load order and proof metadata.
use super::Output;
use crate::schema::{quote, runtime_import};
use std::collections::BTreeMap;
const BOUNDARY: &str = concat!(
    include_str!("../../../../perl/lib/Kataron/Contract.pm"),
    include_str!("../../../../perl/lib/Kataron/Boundary/Value.pm"),
    include_str!("../../../../perl/lib/Kataron/Boundary/Matcher.pm"),
    include_str!("../../../../perl/lib/Kataron/Boundary.pm"),
);

impl Output<'_> {
    pub(super) fn bundle(
        &self,
        path: &str,
        native: bool,
        runtime_only: bool,
    ) -> Result<String, String> {
        let mut modules = BTreeMap::new();
        for (file, doc) in self.checked.docs {
            if file == path || !file.ends_with(".pm") {
                continue;
            }
            if let Some(node) = doc
                .root()
                .children()
                .into_iter()
                .find(|n| n.kind() == "package_statement")
            {
                let name = node.get("name");
                if modules.insert(name, file.as_str()).is_some() {
                    return Err(format!("duplicate module {name}"));
                }
            }
        }
        // Follow literal use edges only. Loading happens in the target Perl
        // process and preserves Perl's ordinary require/import ordering.
        let mut pending = vec![path];
        let mut visited = std::collections::BTreeSet::new();
        let mut sources = vec![];
        while let Some(file) = pending.pop() {
            if !visited.insert(file) {
                continue;
            }
            for node in self.checked.docs[file].root().children() {
                if node.kind() != "use_statement" {
                    continue;
                }
                let key = node.get("module");
                if let Some(&p) = modules.get(key)
                    && !visited.contains(p)
                    && !pending.contains(&p)
                {
                    pending.push(p);
                    sources.push(format!(
                        "{}=>{}",
                        quote(&format!("{}.pm", key.replace("::", "/"))),
                        quote(&self.perl_unit(p, native)?)
                    ));
                }
            }
        }
        let loader = if sources.is_empty() {
            String::new()
        } else {
            format!(
                "BEGIN {{ my %units=({}); unshift @INC, sub ($hook,$name) {{ return unless exists $units{{$name}}; return \\$units{{$name}} }} }}",
                sources.join(",")
            )
        };
        let body = self.perl_unit(path, native)?;
        if native {
            let mut prelude = format!("use v5.40; {}", runtime_import(true));
            if !runtime_only {
                prelude += &self.proof_prelude(crate::collect(self.checked))?;
            }
            return Ok(format!("{prelude}{loader}\n{body}"));
        }
        Ok(format!(
            "use v5.40;\n{{\n{BOUNDARY}\n}}\n{loader}\n#line 1\n{body}"
        ))
    }
    fn perl_unit(&self, path: &str, native: bool) -> Result<String, String> {
        let module = self.checked.docs.keys().position(|s| s == path).unwrap();
        let body = self.perl_body(path, native, module, 0)?;
        if native {
            if path.contains(['\n', '\r', '"']) {
                return Err("invalid native source path".into());
            }
            return Ok(format!(
                "use v5.40; {}#line 1 \"{path}\"\n{body}",
                runtime_import(true)
            ));
        }
        Ok(format!("use v5.40;\n#line 1\n{body}"))
    }
    pub(crate) fn proof_prelude(&self, proofs: Vec<crate::RuntimeProof>) -> Result<String, String> {
        let mut prelude = String::new();
        if !proofs.is_empty() {
            let records =
                serde_json::to_string(&serde_json::json!({"version":2,"functions":proofs}))
                    .map_err(|e| e.to_string())?;
            let files = self
                .checked
                .docs
                .keys()
                .map(|k| format!("{}=>1", quote(k)))
                .collect::<Vec<_>>()
                .join(",");
            prelude += &format!(
                "use Kataron::Runtime::Proof (); CHECK {{ Kataron::Runtime::Proof::install({},+{{{files}}}) }}\n",
                quote(&records)
            );
        }
        Ok(prelude)
    }
}
