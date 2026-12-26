//! Static declarations, dictionaries and their runtime call sites.
use super::Emitter;
use crate::{
    edits::Edits,
    schema::{descriptor, quote},
};
use kataron::{Document, source, syntax::Expr, types::Ty::Static};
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
        let rt = self.boundary();
        let (lhs, rhs) = s.split_once('=').ok_or("missing static body")?;
        let rhs = rhs.trim();
        if lhs.starts_with("data") {
            let name = self.report.static_head(start).ok_or("missing data head")?;
            let id = source::qualify(self.pkg, name);
            let mut variants = self.checked.variants(&id);
            let mut code = String::new();
            if let Some((tag, sig)) = variants.next()
                && tag == name
                && variants.next().is_none()
                && let [t] = sig.args.as_slice()
            {
                if self.native && crate::schema::brand_type(t) {
                    return Ok(format!(
                        "BEGIN {{ Kataron::Runtime::scalar_variant({},'{t}') }} ",
                        quote(&id)
                    ));
                }
                code += &format!(
                    "sub {id}::unwrap ($v) {{ {rt}->check({},$v,+{{}},'{tag} unwrap'); $v->[1] }} ",
                    descriptor(&sig.ret, self.checked)?
                );
            }
            for (tag, sig) in self.checked.variants(&id) {
                if let Some(t) = sig.args.first() {
                    code += &format!(
                        "sub {tag} ($v) {{ {rt}->check({},$v,+{{}},'{tag} payload'); bless ['{tag}',$v],{} }} ",
                        descriptor(t, self.checked)?,
                        quote(&id)
                    );
                } else {
                    code += &format!("sub {tag} () {{ bless ['{tag}'],{} }} ", quote(&id))
                }
            }
            return Ok(code);
        }
        if lhs.starts_with("def") {
            let name = self.report.static_head(start).unwrap_or_default();
            if name.is_empty() {
                return Err("computed definitions require materialization".into());
            }
            if let Some(Static(term)) = self.names.get(name).map(|d| &d.body)
                && let kataron::types::Static::Predicate(_, p) = term.as_ref()
            {
                return Ok(format!("sub {name} ($v) {{local $_=$v; scalar({p})}}"));
            }
            if rhs.starts_with("+{")
                && matches!(self.names.get(name).map(|d| &d.body), Some(Static(_)))
            {
                return Ok(format!("sub {name} () {{ {} }}", erase_inline(rhs)?));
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
