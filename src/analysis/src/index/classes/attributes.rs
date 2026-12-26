//! Project literal field declarations into ordinary method signatures.
//! Attribute storage, input key and public reader need not share a name.
use super::*;
use crate::types::Fields;
use std::collections::BTreeSet;
pub(crate) fn framework(name: &str) -> bool {
    providers::PROVIDERS.attributes.contains_key(name)
}
pub(super) struct Attribute<'a> {
    name: &'a str,
    input: Option<&'a str>,
    reader: Option<&'a str>,
    writer: Option<&'a str>,
    required: bool,
    initialized: bool,
    ty: Ty,
}
pub(super) fn field<'a>(node: Expr<'a>, annotations: &Annotations) -> Option<Attribute<'a>> {
    let scalar = node.native_field()?;
    let var = node.field("left").unwrap_or(node);
    let name = scalar.text().strip_prefix('$')?;
    let mut a = Attribute {
        name,
        input: None,
        reader: None,
        writer: None,
        required: node.field("right").is_none(),
        initialized: true,
        ty: annotations.variable(scalar.span().start).unwrap_or(Unknown),
    };
    if let Some(attrs) = var.child("attrlist") {
        for attr in attrs.children() {
            let value = attr.child("attribute_value").map_or(name, Expr::text);
            match attr.get("name") {
                "param" => a.input = Some(value),
                "reader" => a.reader = Some(value),
                _ => {}
            }
        }
    }
    Some(a)
}
pub(super) fn literal_attr<'a>(
    call: Expr<'a>,
    names: &Names,
    named_constraints: bool,
) -> Option<Attribute<'a>> {
    let args = call.field("arguments")?.list();
    let name = extension::literal(*args.first()?)?;
    let pairs = match args.as_slice() {
        [_, p] if p.kind() == "parenthesized_expression" => p.first()?.list(),
        [_, rest @ ..] => rest.to_vec(),
        _ => return None,
    };
    if !pairs.len().is_multiple_of(2) {
        return None;
    }
    let mut a = Attribute {
        name,
        input: Some(name),
        reader: None,
        writer: None,
        required: false,
        initialized: false,
        ty: Unknown,
    };
    let mut seen = BTreeSet::new();
    for pair in pairs.chunks_exact(2) {
        let v = pair[1];
        let key = extension::literal(pair[0])?;
        if !seen.insert(key) {
            return None;
        }
        match key {
            // Explicit names take precedence regardless of option order.
            "is" => match extension::literal(v)? {
                "ro" => {
                    a.reader.get_or_insert(name);
                }
                "rw" => {
                    a.reader.get_or_insert(name);
                    a.writer.get_or_insert(name);
                }
                "bare" => {}
                _ => return None,
            },
            "isa" if named_constraints => {
                let raw = if v.text() == "__PACKAGE__" {
                    v.text()
                } else {
                    extension::literal(v)?
                };
                a.ty = signature::contract::value(raw, names, &[]).ok()?;
            }
            "reader" => a.reader = Some(extension::literal(v)?),
            "writer" => a.writer = Some(extension::literal(v)?),
            "init_arg" => {
                a.input = if v.text() == "undef" {
                    None
                } else {
                    Some(extension::literal(v)?)
                }
            }
            "required" => {
                a.required = match v.text() {
                    "1" => true,
                    "0" => false,
                    _ => return None,
                }
            }
            "builder" | "default" => a.initialized = true,
            "lazy" => {}
            _ => return None,
        }
    }
    Some(a)
}
impl Attribute<'_> {
    pub(super) fn resolve_type(
        &mut self,
        layouts: &Layouts,
        pkg: &str,
        call: Expr<'_>,
        out: &mut Report,
    ) -> bool {
        if let Some((ty, _)) = layouts.fields(pkg).and_then(|fs| fs.get(self.name)) {
            if self.ty != Unknown && self.ty != *ty {
                out.emit(
                    call.span(),
                    "TypeMismatch",
                    format!("conflicting attribute type for {}", self.name),
                )
            }
            self.ty = ty.clone()
        } else if self.ty == Unknown && !layouts.is_native(pkg) {
            return false;
        }
        true
    }

    pub(super) fn install(
        self,
        path: &str,
        span: crate::Span,
        pkg: &str,
        class: &Definition,
        idx: &mut Index,
        inputs: &mut Fields,
    ) {
        let a = self;
        let mut template = objects::binding(path, span);
        template.annotated = true;
        template.variadic = false;
        template.sig.implicit_args = false;
        template.sig.vars = class.params.clone();
        if let Some(input) = a.input {
            inputs.insert(input.into(), (a.ty.clone(), !a.required || a.initialized));
        }
        if let Some(reader) = a.reader {
            let mut f = template.clone();
            f.sig.args = vec![class.body.clone()];
            f.sig.ret = if a.required || a.initialized {
                a.ty.clone()
            } else {
                a.ty.clone().nullable()
            };
            if a.writer == Some(reader) {
                f.sig.args.push(a.ty.clone());
                f.generated = Some(Accessor::Property);
            }
            idx.insert(format!("#method:{pkg}::{reader}"), f);
        }
        if let Some(writer) = a.writer
            && Some(writer) != a.reader
        {
            let mut f = template;
            f.minimum = 2;
            f.sig.args = vec![class.body.clone(), a.ty];
            f.sig.ret = Unknown;
            f.mutates.insert(0);
            idx.insert(format!("#method:{pkg}::{writer}"), f);
        }
    }
}
