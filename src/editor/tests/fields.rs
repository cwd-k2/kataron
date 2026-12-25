use kataron::Workspace;
#[test]
fn nested_field_rename_preserves_other_owners() {
    let mut w = Workspace::default();
    let src = r#"use Kataron;
def Sale: Type = +{id: Int, item: +{id: Str}};
sub read_id($sale: Sale): Str { $sale->{item}{id} }
my $sale: Sale=+{id=>1,item=>+{id=>'sku'}};
my $id=$sale->{id};
"#;
    w.insert("a.pl", src.into());
    let snapshot = w.snapshot();
    let reports = snapshot.reports();
    assert!(
        reports["a.pl"].issues().is_empty(),
        "{:?}",
        reports["a.pl"].issues()
    );
    for (site, expected) in [
        ("id: Str", ["id: Str", "id=>'sku'", "id} }"]),
        ("id: Int", ["id: Int", "id=>1", "id};"]),
    ] {
        let g = kataron_editor::field_group(&snapshot, "a.pl", src.find(site).unwrap()).unwrap();
        assert_eq!(g.sites.len(), 3);
        for text in expected {
            assert!(
                g.sites
                    .iter()
                    .any(|v| v.location.span.start == src.find(text).unwrap()),
                "{text}"
            );
        }
    }
}

#[test]
fn rename_requires_write_access_to_every_field_site() {
    use kataron_editor::navigation::Navigation;
    let mut ws = Workspace::default();
    let src = "use Catalog (); my $item=Catalog::item(); my $price=$item->{price};";
    ws.insert("app.pl", src.into());
    ws.insert(
        "Catalog.pt",
        "package Catalog; def Item: Type = +{price: Int}; sub item(): Item;".into(),
    );
    let snapshot = ws.snapshot();
    let nav = Navigation::new(&snapshot);
    let target = || nav.target("app.pl", src.rfind("price").unwrap()).unwrap();
    let edits = nav.rename(target(), "cost", |_| false).unwrap();
    for path in ["app.pl", "Catalog.pt"] {
        assert!(edits.iter().any(|edit| edit.location.file == path));
        assert_eq!(
            nav.rename(target(), "cost", |file| file == path).err(),
            Some("rename would modify an installed declaration")
        );
    }
}
