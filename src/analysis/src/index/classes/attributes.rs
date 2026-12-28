//! Project literal field declarations into ordinary method signatures.
//! Attribute storage, input key and public reader need not share a name.
use super::*;
use crate::types::Fields;
pub(crate) use providers::attributes::Initializer;
pub(crate) fn framework(name: &str) -> bool {
    providers::PROVIDERS.attributes.contains_key(name)
}
#[derive(Clone)]
pub(crate) struct Attribute<'a> {
    name: &'a str,
    native: bool,
    established: bool,
    input: Option<&'a str>,
    reader: Option<&'a str>,
    writer: Option<&'a str>,
    required: bool,
    lazy: bool,
    pub initializer: Option<Initializer<Expr<'a>>>,
    pub ty: Ty,
}
pub(super) fn field<'a>(node: Expr<'a>, annotations: &Annotations) -> Option<Attribute<'a>> {
    let scalar = node.native_field()?;
    let var = node.field("left").unwrap_or(node);
    let name = scalar.text().strip_prefix('$')?;
    let mut a = Attribute {
        name,
        native: true,
        established: false,
        input: None,
        reader: None,
        writer: None,
        required: false,
        lazy: false,
        initializer: node.field("right").map(Initializer::Default),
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
    a.required = a.input.is_some() && a.initializer.is_none();
    Some(a)
}
type Options<'a> = Vec<Option<providers::attributes::OptionValue<'a, Expr<'a>>>>;
fn options(call: Expr<'_>) -> Option<(&str, Options<'_>)> {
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
    let options = pairs
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let site = pair[1];
            Some(providers::attributes::OptionValue {
                key: extension::literal(pair[0])?,
                literal: extension::literal(site),
                text: site.text(),
                site,
            })
        })
        .collect();
    Some((name, options))
}
pub(crate) fn method_names<'a>(
    call: Expr<'a>,
    model: &providers::Attributes,
) -> Option<std::collections::BTreeMap<&'a str, providers::attributes::MemberShape>> {
    let (name, args) = options(call)?;
    Some(model.interpret(name, args)?.methods)
}

pub(super) fn literal_attr<'a>(
    call: Expr<'a>,
    names: &Names,
    model: &providers::Attributes,
) -> Option<Attribute<'a>> {
    let (name, options) = options(call)?;
    let projection = model.interpret(name, options)?.contract?;
    let ty = match projection.constraint {
        Some(raw) => signature::contract::value(raw, names, &[]).ok()?,
        None => Unknown,
    };
    Some(Attribute {
        name,
        ty,
        native: false,
        established: false,
        input: projection.input,
        reader: projection.reader,
        writer: projection.writer,
        required: projection.required,
        lazy: projection.lazy,
        initializer: projection.initializer,
    })
}
impl<'a> Attribute<'a> {
    pub(super) fn name(&self) -> &'a str {
        self.name
    }
    pub(super) fn seeded(&self) -> bool {
        self.required && self.input.is_some() || self.initializer.is_some()
    }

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

    pub(super) fn verify_presence(
        &mut self,
        pkg: &str,
        call: Expr<'_>,
        established: bool,
        layouts: &Layouts,
        out: &mut Report,
    ) {
        self.established = established;
        let promised = self.native
            || layouts
                .fields(pkg)
                .and_then(|fs| fs.get(self.name))
                .is_some_and(|(_, optional)| !optional);
        if promised
            && !self.established
            && self.ty != Unknown
            && self.ty.accepts(&Undef) != crate::types::Verdict::Ok
        {
            out.emit(
                call.span(),
                "UninitializedField",
                format!("{} may be undef after construction", self.name),
            );
        }
    }
    pub(super) fn install(
        &self,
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
            inputs.insert(
                input.into(),
                (a.ty.clone(), !a.required || a.initializer.is_some()),
            );
        }
        if let Some(reader) = a.reader {
            let mut f = template.clone();
            f.sig.args = vec![class.body.clone()];
            f.sig.ret = if a.established {
                a.ty.clone()
            } else {
                a.ty.clone().nullable()
            };
            if a.lazy && a.initializer.is_some() {
                // The first read may install the computed value.
                f.generated = Some(Accessor::Read);
                f.mutates.insert(0);
            }
            if a.writer == Some(reader) {
                f.sig.args.push(a.ty.clone());
                f.generated = Some(Accessor::Property);
            }
            idx.insert(crate::index::MemberKey::Method(pkg, reader).key(), f);
        }
        if let Some(writer) = a.writer
            && Some(writer) != a.reader
        {
            let mut f = template;
            f.minimum = 2;
            f.generated = Some(Accessor::Write);
            f.sig.args = vec![class.body.clone(), a.ty.clone()];
            f.sig.ret = Unknown;
            f.mutates.insert(0);
            idx.insert(crate::index::MemberKey::Method(pkg, writer).key(), f);
        }
    }
}
