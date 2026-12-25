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
