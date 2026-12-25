//! Translate disjoint source byte ranges into the LSP delta encoding.
//! Count UTF-16 only over new text, including on long single-line files.
use super::*;
use kataron::Report;
use kataron_editor::highlight::Kind;

// Keep the wire order and the numeric mapping in one declaration.
macro_rules! legend {
    ($($kind:ident => $name:literal),+ $(,)?) => {
        const LEGEND: &[&str] = &[$($name),+];
        fn token_index(kind:Kind)->usize {
            enum Wire { $($kind),+ }
            match kind { $(Kind::$kind => Wire::$kind as usize),+ }
        }
    };
}
legend! {
Keyword => "keyword",
Type => "type",
TypeParameter => "typeParameter",
Namespace => "namespace",
Function => "function",
Method => "method",
Parameter => "parameter",
Variable => "variable",
Property => "property",
EnumMember => "enumMember",
Operator => "operator",
Number => "number",
String => "string",
Regexp => "regexp",
Comment => "comment",
}
pub(super) fn capabilities() -> Json {
    json!({"legend":{"tokenTypes":LEGEND,"tokenModifiers":["declaration","defaultLibrary"]},"full":true,"range":true})
}

pub(super) fn encode(doc: &Document, report: &Report, visible: Span) -> Json {
    let mut data = vec![];
    let mut last = 0;
    let mut previous_len = 0;
    for token in kataron_editor::highlight::collect(doc, report) {
        let mut start = token.span.start.max(visible.start);
        let end = token.span.end.min(visible.end);
        if start >= end {
            continue;
        }
        for line in doc.text[start..end].split_inclusive('\n') {
            let content = line.trim_end_matches(['\r', '\n']);
            if !content.is_empty() {
                let gap = &doc.text[last..start];
                let rows = gap.bytes().filter(|b| *b == b'\n').count();
                let col = if rows == 0 {
                    previous_len + gap.encode_utf16().count()
                } else {
                    gap.rsplit('\n').next().unwrap().encode_utf16().count()
                };
                let len = content.encode_utf16().count();
                let flags = usize::from(token.declaration) | usize::from(token.builtin) << 1;
                data.extend([rows, col, len, token_index(token.kind), flags]);
                last = start + content.len();
                previous_len = len;
            }
            start += line.len();
        }
    }
    json!({"data":data})
}
