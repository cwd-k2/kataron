use kataron::{Document, Workspace};
use kataron_editor::{Category, complete};

#[test]
fn public_resource_names_are_available_in_type_positions() {
    let source = "sub f($v: DirHandle) { $v }";
    let mut ws = Workspace::default();
    ws.insert("a.pl", source.into());
    let report = ws.analyze().remove("a.pl").unwrap();
    assert!(report.issues().is_empty());
    let doc = Document::new(source.into());
    let items = complete(&doc, &report, "a.pl", source.find("DirHandle").unwrap());
    for name in ["IO::Handle", "DirHandle", "ValidationError", "Int"] {
        assert_eq!(
            items
                .iter()
                .filter(|item| matches!(item.category, Category::Type) && item.label == name)
                .count(),
            1,
            "{name}"
        );
    }
}
