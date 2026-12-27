use kataron_syntax::Document;

#[test]
fn growing_the_scanner_buffer_preserves_byte_offsets_after_edits() {
    let params = (0..40)
        .map(|i| format!("$x{i}: Int"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut doc = Document::new(format!("# 型\nsub many({params}): Int {{ $x0 }}"));
    let start = doc.text.find("Int").unwrap();
    doc.replace(start..start + 3, "Str");
    let contracts = doc.root().contracts().unwrap();
    let header = contracts.subs.values().next().unwrap();
    assert_eq!(header.args.len(), 40);
    assert_eq!(header.args[0].as_deref(), Some("Str"));
    assert_eq!(header.args[39].as_deref(), Some("Int"));
    assert_eq!(header.result.as_deref(), Some("Int"));
}

#[test]
fn only_a_plus_on_a_hash_literal_is_transparent_to_shape_checks() {
    for (source, hash) in [
        ("+{};", true),
        ("+{outer => +{n => 1}};", true),
        ("+$value;", false),
        ("+(1, 2);", false),
        ("-42;", false),
    ] {
        let doc = Document::new(source.into());
        let expr = doc.root().first().unwrap().first().unwrap();
        let inner = expr.without_hashref_plus();
        if hash {
            assert_eq!(inner.kind(), "anonymous_hash_expression");
            assert_eq!(inner.span().start, expr.span().start + 1);
            assert_eq!(inner.span().end, expr.span().end);
        } else {
            assert_eq!(inner.id(), expr.id(), "{source}");
        }
    }
}

#[test]
fn qualified_hash_operands_preserve_argument_boundaries_and_source_offsets() {
    for source in ["CORE::bless +{x=>42},'C';", "CORE::bless(+{x=>42},'C');"] {
        let doc = Document::new(source.into());
        let call = doc.root().first().unwrap().first().unwrap();
        assert_eq!(call.get("function"), "CORE::bless");
        let args = call.field("arguments").unwrap().list();
        assert_eq!(args.len(), 2);
        assert_eq!(
            args[0].without_hashref_plus().kind(),
            "anonymous_hash_expression"
        );
        assert_eq!(args[1].span().start, source.find("'C'").unwrap());
        assert_eq!(args[1].text(), "'C'");
        assert_eq!(doc.text.as_str(), source);
    }
}
