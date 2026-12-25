//! Definition and rename queries share the same binding and field identities.
use crate::{FieldGroup, field_group};
use kataron::{Location, Symbol, source, workspace::Snapshot};

pub struct Navigation<'a> {
    snapshot: &'a Snapshot,
}
pub enum Target<'a> {
    Binding(&'a Symbol),
    Field(FieldGroup),
}
pub struct Edit {
    pub location: Location,
    pub text: String,
}

impl<'a> Navigation<'a> {
    pub fn new(snapshot: &'a kataron::workspace::Snapshot) -> Self {
        Self { snapshot }
    }
}
impl Navigation<'_> {
    pub fn target(&self, file: &str, at: usize) -> Option<Target<'_>> {
        let Some(symbol) = self.snapshot.reports().get(file)?.at(at) else {
            return field_group(self.snapshot, file, at).map(Target::Field);
        };
        // Rules can provide a signature without a corresponding source definition.
        if !symbol.declaration && symbol.def.file == file && symbol.def.span == symbol.span {
            return None;
        }
        Some(Target::Binding(symbol))
    }

    fn uses<'a>(&'a self, symbol: &'a Symbol) -> impl Iterator<Item = (&'a str, &'a Symbol)> {
        self.snapshot
            .reports()
            .iter()
            .flat_map(move |(file, report)| {
                report
                    .symbols()
                    .iter()
                    .filter(move |other| other.def == symbol.def)
                    .map(move |s| (file.as_str(), s))
            })
    }

    pub fn references(&self, target: Target<'_>, declarations: bool) -> Vec<Location> {
        match target {
            Target::Binding(symbol) => self
                .uses(symbol)
                .filter(|(_, s)| declarations || !s.declaration)
                .map(|(file, s)| Location {
                    file: file.into(),
                    span: s.span.clone(),
                })
                .collect(),
            Target::Field(group) => group
                .sites
                .into_iter()
                .filter(|s| declarations || !s.declaration)
                .map(|s| s.location)
                .collect(),
        }
    }

    /// Validate the entire edit set before handing any part to a client.
    pub fn rename(
        &self,
        target: Target<'_>,
        name: &str,
        read_only: impl Fn(&str) -> bool,
    ) -> Result<Vec<Edit>, &'static str> {
        let edits = match target {
            Target::Field(group) => {
                if group.dynamic || !group.sites.iter().any(|s| s.declaration) {
                    return Err("field has no unique static ownership or uses dynamic keys");
                }
                if !source::identifier(name) || group.siblings.contains(name) {
                    return Err("invalid or conflicting field name");
                }
                group
                    .sites
                    .into_iter()
                    .map(|site| Edit {
                        location: site.location,
                        text: name.into(),
                    })
                    .collect()
            }
            Target::Binding(symbol) => {
                let name = name.trim_start_matches(['$', '@', '%']);
                if !source::identifier(name) {
                    return Err("expected an identifier");
                }
                let mut edits = Vec::new();
                for (file, usage) in self.uses(symbol) {
                    let prefix = if let Some(i) = usage.name.rfind("::") {
                        &usage.name[..i + 2]
                    } else if usage.name.starts_with(['$', '@', '%', '&']) {
                        &usage.name[..1]
                    } else {
                        ""
                    };
                    let text = format!("{prefix}{name}");
                    if self.conflict(file, usage, &text) {
                        return Err("name already declared");
                    }
                    edits.push(Edit {
                        location: Location {
                            file: file.into(),
                            span: usage.span.clone(),
                        },
                        text,
                    });
                }
                edits
            }
        };
        if edits.iter().any(|edit| read_only(&edit.location.file)) {
            return Err("rename would modify an installed declaration");
        }
        Ok(edits)
    }

    fn conflict(&self, file: &str, usage: &Symbol, replacement: &str) -> bool {
        let report = &self.snapshot.reports()[file];
        let doc = &self.snapshot.workspace().docs[file];
        let pkg = doc.package_at(usage.span.start);
        let local = report.symbols().iter().any(|x| {
            x.declaration
                && x.name == replacement
                && x.def != usage.def
                && (report.visible(x, usage.span.start)
                    || usage.declaration && report.visible(usage, x.span.start))
                && (x.name.starts_with(['$', '@', '%']) || doc.package_at(x.span.start) == pkg)
        });
        local
            || report
                .package_types(pkg)
                .and_then(|names| names.get(replacement))
                .is_some_and(|x| x.def != usage.def)
    }
}
