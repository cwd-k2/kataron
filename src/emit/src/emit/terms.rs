//! Static declarations, dictionaries and their runtime call sites.
use super::Emitter;
use crate::{edits::Edits, schema::descriptor};
use kataron::{
    Document,
    syntax::Expr,
    types::{Static as Term, Ty::Static},
};
impl Emitter<'_> {
    // A resolved dictionary replaces the entire expression.
    pub(super) fn rewrite_call(&mut self, n: Expr<'_>) -> Result<bool, String> {
        let rt = self.boundary();
        let start = n.span().start;
        if let Some(f) = n.field("function") {
            let name = f.text();
            if name == "match" {
                self.edits.replace(f.span(), format!("{rt}->dispatch"))
            }
            if name == "decide" {
                self.edits.replace(f.span(), "scalar".to_string())
            }
            if n.contracts()
                .is_some_and(|c| c.validations.contains_key(&start))
            {
                if name == "resolve" {
                    let (key, _) = self.annotations.dictionary(start)?;
                    let value = self
                        .dictionaries
                        .get(&(self.pkg.to_owned(), key.to_owned()))
                        .ok_or("dictionary must precede use")?;
                    self.edits.replace(n.span(), value.clone());
                    return Ok(true);
                }
                if name == "validate" {
                    let ty = self.annotations.validation(start)?;
                    let arg = n.field("arguments").ok_or("missing validation subject")?;
                    self.edits.replace(f.span(), format!("{rt}->validate"));
                    self.edits.at(
                        arg.span().start,
                        format!("{},\\&Ok,\\&Err,", descriptor(&ty, self.checked)?),
                    )
                }
            }
        }
        Ok(false)
    }
    pub(super) fn term(&mut self, s: &str, start: usize) -> Result<String, String> {
        if s.strip_prefix("def")
            .is_some_and(|s| s.trim_start().starts_with("__PACKAGE__"))
        {
            return Ok(String::new());
        }
        let (lhs, rhs) = s.split_once('=').ok_or("missing static body")?;
        let rhs = rhs.trim();
        if lhs.starts_with("def") {
            let name = self.report.static_head(start).unwrap_or_default();
            if name.is_empty() {
                return Err("computed definitions require materialization".into());
            }
            let local = self.annotations.local_body(name, start);
            let binding = local.or_else(|| self.names.get(name).map(|d| &d.body));
            let prefix = if local.is_some() { "my " } else { "" };
            // A static record type and a runtime dictionary both use +{}.
            // Only the resolved binding decides whether a sub is emitted.
            if let Some(Static(term)) = binding {
                return match term.as_ref() {
                    Term::Predicate { body: p, .. } => Ok(format!(
                        "{prefix}sub {name} ($v) {{local $_=$v; scalar({p})}}"
                    )),
                    Term::Dictionary(_) => Ok(format!(
                        "{prefix}sub {name} () {{ {} }}",
                        erase_inline(rhs)?
                    )),
                    _ => Ok(String::new()),
                };
            }
        }
        if lhs.starts_with("impl")
            && let Some(key) = self.report.static_head(start)
        {
            let var = format!("$__kataron_dict_{start}");
            self.dictionaries
                .insert((self.pkg.to_owned(), key.into()), var.clone());
            return Ok(format!("my {var} = {}", erase_inline(rhs)?));
        }
        Ok(String::new())
    }
}
fn erase_inline(raw: &str) -> Result<String, String> {
    let d = Document::new(format!("{raw};"));
    let mut e = Edits::default();
    if let Some(c) = d.root().contracts() {
        e.erase.extend(c.erasures.clone())
    }
    e.apply(raw)
}
