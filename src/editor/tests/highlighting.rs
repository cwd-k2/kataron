use kataron::{Document, Workspace};
use kataron_editor::highlight::Kind::*;

#[test]
fn shadowing_in_interpolation() {
    let src =
        "use Kataron;\nsub foo($n: Int): Str {\n { my $n = 5; say \"now $n\"; }\n \"was $n\";\n}";
    let roles = tokens(src)
        .into_iter()
        .filter(|(word, _, _)| *word == "$n")
        .map(|(_, kind, _)| kind)
        .collect::<Vec<_>>();
    assert_eq!(roles, [Parameter, Variable, Variable, Parameter]);
}

fn tokens(src: &str) -> Vec<(&str, kataron_editor::highlight::Kind, bool)> {
    let mut w = Workspace::default();
    w.insert("demo.pl", src.into());
    let r = w.analyze().remove("demo.pl").unwrap();
    let doc = Document::new(src.into());
    let mut end = 0;
    kataron_editor::highlight::collect(&doc, &r)
        .into_iter()
        .map(|t| {
            assert!(t.span.start >= end && !t.span.is_empty(), "{t:?}");
            end = t.span.end;
            (&src[t.span], t.kind, t.declaration)
        })
        .collect()
}

#[test]
fn checkout_distinguishes_names_by_use() {
    let pricing = tokens(include_str!("../../../example/checkout/lib/Pricing.pm"));
    let roles = |word: &str| {
        pricing
            .iter()
            .filter(|(s, _, _)| *s == word)
            .map(|(_, k, d)| (*k, *d))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        roles("shipping"),
        [
            (Property, true),
            (Function, true),
            (Function, false),
            (Property, false)
        ]
    );
    assert_eq!(
        roles("$subtotal"),
        [
            (Parameter, true),
            (Parameter, false),
            (Variable, true),
            (Variable, false),
            (Variable, false),
            (Variable, false)
        ]
    );
    let receipt = tokens(include_str!("../../../example/checkout/receipt.pl"));
    for expected in [
        ("Pricing", Namespace, false),
        ("quote", Function, false),
        ("quote", Property, false),
        ("tracking", Property, true),
        ("tracking", Property, false),
        ("$price", Variable, true),
        ("$price", Variable, false),
    ] {
        assert!(receipt.contains(&expected), "{expected:?}");
    }
}

#[test]
fn generics_patterns_and_constructors() {
    let t = tokens(include_str!("../../../example/generics.pl"));
    for expected in [
        ("T", TypeParameter, true),
        ("T", TypeParameter, false),
        ("Result", Type, true),
        ("Ok", EnumMember, true),
        ("match", Keyword, false),
    ] {
        assert!(t.contains(&expected), "{expected:?}");
    }
    assert_eq!(
        t.iter()
            .filter(|v| **v == ("Ok", EnumMember, false))
            .count(),
        2
    );
}

#[test]
fn literals_and_perl_outside_annotations() {
    let t = tokens(
        r#"# def Hidden: Type = Int;
my $s = 'def Fake: Type = Int;';
my $n = $obj->price(42);
say $row->{"price"} if $s =~ /abc/;
"#,
    );
    assert!(!t.iter().any(|(_, k, _)| matches!(k, Type | TypeParameter)));
    for expected in [
        ("price", Method, false),
        ("\"price\"", Property, false),
        ("42", Number, false),
        ("abc", Regexp, false),
        ("=~", Operator, false),
        ("if", Keyword, false),
    ] {
        assert!(t.contains(&expected), "{expected:?} {t:?}");
    }
    assert_eq!(t[0].1, Comment);
    assert!(t.iter().any(|(s, k, _)| *k == String && s.contains("Fake")));
}

#[test]
fn heredocs_data_and_static_functions() {
    let t = tokens(
        r#"my $row = +{ 'sku' => 1 };
my $q = <<'SQL';
def Fake: Type = Str;
SQL
__END__
def Ignored: Type = Int;
"#,
    );
    assert!(t.contains(&("'sku'", Property, false)));
    assert!(t.contains(&("<<'SQL'", String, false)));
    assert!(t.contains(&("__END__", Keyword, false)));
    assert!(!t.iter().any(|(_, k, _)| *k == Type));
    let proofs = tokens(include_str!("../../../example/proofs/logic.pl"));
    assert!(proofs.contains(&("compose", Function, true)));
}
