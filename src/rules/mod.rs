//! Data-only rules shared by file analysis, the command line and the editor.
mod fields;
use crate::{
    extension, signature,
    syntax::Expr,
    types::{Bindings, Sig, Ty},
};
pub(crate) use fields::project;
use serde::Deserialize;
use std::{collections::BTreeMap, fs, io::Read, path::Path};

pub const MANIFEST: &str = "typist.rules.json";
const LIMIT: u64 = 1_048_576;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    rules: Vec<Rule>,
}

#[derive(Deserialize, Debug, PartialEq, Eq, Clone)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Rule {
    Type {
        module: String,
        name: String,
        r#type: String,
    },
    Call {
        module: String,
        name: String,
        signature: String,
        when: Option<(usize, String)>,
    },
    Field(Field),
}

#[derive(Deserialize, Debug, PartialEq, Eq, Clone)]
#[serde(deny_unknown_fields)]
struct Field {
    module: String,
    name: String,
    constructor: String,
    type_key: String,
    wrapper: Option<String>,
    #[serde(default)]
    literals: BTreeMap<String, String>,
    access_key: String,
    read: String,
    write: String,
    required_key: String,
}

#[derive(Default, Clone)]
struct Cases {
    default: Option<Sig>,
    argument: Option<usize>,
    by_literal: BTreeMap<String, Sig>,
}
#[derive(Default, Clone)]
pub struct Rules {
    types: BTreeMap<String, Bindings>,
    calls: BTreeMap<String, Cases>,
    fields: BTreeMap<String, BTreeMap<String, Field>>,
}

fn identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
fn qualified(s: &str) -> bool {
    s.split("::").all(identifier)
}

impl Rules {
    pub fn load(path: &Path) -> Result<Self, String> {
        Self::from_files(&[path])
    }
    pub fn from_files(paths: &[&Path]) -> Result<Self, String> {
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
        Self::parse(sources.iter().map(Vec::as_slice))
    }
    pub fn parse<'a>(sources: impl IntoIterator<Item = &'a [u8]>) -> Result<Self, String> {
        let mut raw = vec![];
        let mut size = 0;
        for bytes in sources {
            size += bytes.len();
            if size > LIMIT as usize {
                return Err("rule manifests exceed 1 MiB".into());
            }
            let manifest: Manifest =
                serde_json::from_slice(bytes).map_err(|e| format!("invalid rule manifest: {e}"))?;
            if manifest.version != 1 {
                return Err(format!("unsupported rule version {}", manifest.version));
            }
            raw.extend(manifest.rules);
        }
        let mut result = Self::default();
        // Compile aliases before signatures regardless of registration order.
        for rule in &raw {
            let (module, name) = match rule {
                Rule::Type { module, name, .. } | Rule::Call { module, name, .. } => (module, name),
                Rule::Field(r) => (&r.module, &r.name),
            };
            if !qualified(module) || !identifier(name) {
                return Err(format!("invalid rule target {module}::{name}"));
            }
            if let Rule::Type { r#type: expr, .. } = rule {
                let ty = signature::value(expr, &Bindings::new())?;
                if !extension::valid_name(name) || ty == Ty::Void {
                    return Err(format!("invalid type rule {name}"));
                }
                let prev = result
                    .types
                    .entry(module.clone())
                    .or_default()
                    .insert(name.clone(), ty.clone());
                if prev.is_some_and(|x| x != ty) {
                    return Err(format!("conflicting type rule {module}::{name}"));
                }
            }
        }
        let empty = Bindings::new();
        for rule in raw {
            match rule {
                Rule::Type { .. } => {}
                Rule::Call {
                    module,
                    name,
                    signature,
                    when,
                } => {
                    let key = format!("{module}::{name}");
                    let sig = signature::signature(
                        &signature,
                        result.types.get(&module).unwrap_or(&empty),
                    )
                    .map_err(|e| format!("{key}: {e}"))?;
                    let cases = result.calls.entry(key.clone()).or_default();
                    let prev = if let Some((i, value)) = when {
                        if i >= sig.args.len() || cases.argument.is_some_and(|idx| idx != i) {
                            return Err(format!("invalid discriminator for {key}"));
                        }
                        cases.argument = Some(i);
                        cases.by_literal.insert(value, sig.clone())
                    } else {
                        cases.default.replace(sig.clone())
                    };
                    if prev.is_some_and(|s| s != sig) {
                        return Err(format!("conflicting call rule {key}"));
                    }
                }
                Rule::Field(r) => {
                    r.validate()?;
                    let entries = result.fields.entry(r.module.clone()).or_default();
                    if entries
                        .insert(r.name.clone(), r.clone())
                        .is_some_and(|old| old != r)
                    {
                        return Err(format!("conflicting field rule {}::{}", r.module, r.name));
                    }
                }
            }
        }
        Ok(result)
    }
    pub(crate) fn imports(&self, root: Expr<'_>, names: &mut Bindings, out: &mut crate::Report) {
        for n in root
            .children()
            .into_iter()
            .filter(|n| n.kind() == "use_statement")
        {
            let Some(types) = self.types.get(n.get("module")) else {
                continue;
            };
            let Some(list) = n.child("quoted_word_list") else {
                continue;
            };
            for key in list.get("content").split_whitespace() {
                if let Some(t) = types.get(key) {
                    if names.insert(key.into(), t.clone()).is_some() {
                        out.emit(
                            list.span(),
                            "DuplicateDefinition",
                            format!("duplicate type {key}"),
                        );
                    }
                }
            }
        }
    }
    pub(crate) fn call(&self, key: &str, args: &[Expr<'_>]) -> Option<Result<&Sig, ()>> {
        let cases = self.calls.get(key)?;
        let selected = cases.argument.and_then(|i| {
            if args
                .iter()
                .take(i + 1)
                .any(|arg| matches!(arg.kind(), "array" | "hash" | "list_expression"))
            {
                return None;
            }
            args.get(i)
                .copied()
                .and_then(extension::literal)
                .and_then(|k| cases.by_literal.get(k))
        });
        Some(selected.or(cases.default.as_ref()).ok_or(()))
    }
}
