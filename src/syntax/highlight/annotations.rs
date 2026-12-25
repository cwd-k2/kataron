use super::{Bindings, Document, Highlight, Kind::*, Ty};
use crate::{syntax::lexemes::Part, types::Static};

pub(super) fn collect(doc: &Document, bindings: &Bindings<'_>, out: &mut Vec<Highlight>) {
    doc.contract_parts(|span, part| {
        let name = &doc.text[span.clone()];
        let symbol = bindings.at(&span);
        let mut declaration = symbol.is_some_and(|s| s.declaration);
        let kind = match part {
            Part::Brace => return,
            Part::Operator => Operator,
            Part::Number => Number,
            Part::Text => String,
            Part::Comment => Comment,
            Part::Variable => Variable,
            Part::Name => match name {
                _ if bindings.report.constructors.contains_key(&span.start) => {
                    declaration = true;
                    EnumMember
                }
                _ if symbol.is_some_and(|s| matches!(s.ty, Ty::Var(_))) => TypeParameter,
                _ if symbol.is_some_and(
                    |s| matches!(&s.ty, Ty::Static(v) if matches!(**v, Static::Value(Ty::Fn(_)))),
                ) =>
                {
                    Function
                }
                _ if declaration => Type,
                _ if doc.contract_label(span.end) => {
                    declaration = true;
                    Property
                }
                "def" | "data" | "where" | "impl" | "axiom" | "auto_prove" | "sub" => Keyword,
                _ if name.starts_with(char::is_uppercase) => Type,
                _ => return,
            },
        };
        out.push(Highlight {
            span,
            kind,
            declaration,
            builtin: false,
        });
    })
}
