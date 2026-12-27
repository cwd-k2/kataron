use kataron::Report;

fn inferred(report: &Report, name: &str, expected: &str) {
    let s = report
        .symbols()
        .iter()
        .find(|s| s.declaration && s.name == name)
        .unwrap_or_else(|| panic!("missing {name}: {:?}", report.issues()));
    assert_eq!(s.notation(), expected, "{name}: {:?}", report.issues());
}

const API: &str = r#"
package Shop::Catalog;
our @EXPORT = qw(product);
our @EXPORT_OK = qw(Item lookup stock);
def Item: Type = +{ name: Str, price: Int };
sub product($id: Int): Item;
sub lookup<a: Type>($key: a): a;
sub stock($class: Any, $id: Int): Int;
"#;

mod arguments;
mod arity;
mod context;
mod declarations;
mod discovery;
mod hash_reads;
mod interpolation;
mod providers;
mod releases;
