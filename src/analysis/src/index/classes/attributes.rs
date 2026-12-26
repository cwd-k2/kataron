//! Project literal field declarations into ordinary method signatures.
//! Attribute storage, input key and public reader need not share a name.
use super::*;
use crate::types::Fields;
use std::collections::BTreeSet;
pub(crate) fn framework(name: &str) -> bool {
    providers::PROVIDERS.attributes.contains_key(name)
}
struct Attribute<'a> {
    name: &'a str,
    input: Option<&'a str>,
    reader: Option<&'a str>,
    writer: Option<&'a str>,
    required: bool,
    initialized: bool,
    ty: Ty,
}
fn field<'a>(node: Expr<'a>, names: &Names) -> Option<Attribute<'a>> {
    let var = node.field("left").unwrap_or(node);
    if var.kind() != "variable_declaration" || !var.text().starts_with("field ") {
        return None;
    }
    let scalar = var.child("scalar")?;
    let name = scalar.text().strip_prefix('$')?;
    let mut a = Attribute {
        name,
        input: None,
        reader: None,
        writer: None,
        required: node.field("right").is_none(),
        initialized: true,
        ty: names
            .get(&format!("#field:{}", scalar.text()))
            .map_or(Unknown, |d| d.body.clone()),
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
fn literal_attr<'a>(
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
    if a.ty == Unknown && fields(names).and_then(|f| f.get(name)).is_none() {
        return None;
    }
    Some(a)
}
pub(in crate::index) fn members(
    path: &str,
    statements: &[(&str, Expr<'_>)],
    packages: &BTreeMap<String, Names>,
    idx: &mut Index,
    out: &mut Report,
    projected: &mut BTreeSet<usize>,
) {
    let mut constructors = BTreeMap::<&str, Fields>::new();
    let mut native = BTreeSet::new();
    let mut frameworks = BTreeMap::new();
    let mut custom = BTreeSet::new();
    for &(pkg, n) in statements {
        if n.native_class() {
            native.insert(pkg);
            constructors.entry(pkg).or_default();
        }
        if n.kind() == "use_statement"
            && let Some(model) = providers::PROVIDERS.attributes.get(n.get("module"))
        {
            frameworks.insert(pkg, model);
        }
        if n.get("name") == "BUILDARGS" {
            custom.insert(pkg);
        }
        if n.kind() != "expression_statement" {
            continue;
        }
        let Some(call) = n.first() else { continue };
        if frameworks.contains_key(pkg) && finalizes_class(call) {
            projected.insert(call.span().start);
            continue;
        }
        let names = &packages[pkg];
        let Some(class) = names.get("__PACKAGE__") else {
            continue;
        };
        let at = call.span().start;
        let attr = if native.contains(pkg) {
            field(call, names)
        } else if frameworks.contains_key(pkg) {
            if call.get("function") == "extends"
                && call
                    .field("arguments")
                    .and_then(extension::literal)
                    .is_some()
            {
                projected.insert(at);
                continue;
            }
            if call.get("function") != "has" {
                continue;
            }
            literal_attr(call, names, frameworks[pkg].named_constraints)
        } else {
            continue;
        };
        let Some(mut a) = attr else { continue };
        if let Some((ty, _)) = fields(names).and_then(|fs| fs.get(a.name)) {
            if a.ty != Unknown && a.ty != *ty {
                out.emit(
                    call.span(),
                    "TypeMismatch",
                    format!("conflicting attribute type for {}", a.name),
                )
            }
            a.ty = ty.clone()
        }
        // Check agreement even if an explicit rule installed the accessor.
        if !projected.insert(at) {
            continue;
        }
        a.install(path, call.span(), pkg, class, idx, &mut constructors);
    }
    for (pkg, fields) in constructors {
        if custom.contains(pkg) {
            continue;
        }
        let Some(class) = packages[pkg].get("__PACKAGE__") else {
            continue;
        };
        let binding = idx.entry(format!("#named:{pkg}::new")).or_insert_with(|| {
            let mut f = objects::binding(path, 0..0);
            f.generated = Some(Accessor::Constructor);
            f.sig.args = vec![Record(Fields::new())];
            f.sig.ret = class.body.clone();
            f
        });
        if binding.generated == Some(Accessor::Constructor)
            && let Some(Record(inputs)) = binding.sig.args.first_mut()
        {
            binding.sig.vars = class.params.clone();
            for (name, ty) in fields {
                inputs.entry(name).or_insert(ty);
            }
        }
    }
}

impl Attribute<'_> {
    fn install<'p>(
        self,
        path: &str,
        span: crate::Span,
        pkg: &'p str,
        class: &Definition,
        idx: &mut Index,
        constructors: &mut BTreeMap<&'p str, Fields>,
    ) {
        let a = self;
        let mut template = objects::binding(path, span);
        template.annotated = true;
        template.variadic = false;
        template.sig.implicit_args = false;
        template.sig.vars = class.params.clone();
        if let Some(input) = a.input {
            constructors
                .entry(pkg)
                .or_default()
                .insert(input.into(), (a.ty.clone(), !a.required || a.initialized));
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
fn finalizes_class(call: Expr<'_>) -> bool {
    call.get("method") == "make_immutable"
        && call.field("invocant").is_some_and(|meta| {
            meta.get("method") == "meta"
                && meta.get("invocant") == "__PACKAGE__"
                && meta.field("arguments").is_none()
        })
        && call.field("arguments").is_none()
}
