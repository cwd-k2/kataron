use super::{analyze, types};

#[test]
fn imported_models_check_destinations_and_leave_dynamic_shapes_open() {
    let r = analyze(
        r#"
use Getopt::Long;
use JSON::PP;
use File::Spec::Functions qw(catfile);
my $name; my $amount=1;
GetOptions('name=s'=>\$name,'size|s=i'=>\$amount);
my $seen=$name;my $next=$amount;
my $bad: Int=1;GetOptions('word=s'=>\$bad);
my $codec=JSON::PP->new;
my $text='{"obj":{"n":42}}';
my $data=$codec->decode($text);
my $answer=$data->{obj}{n};
my $typo=$data->{missing};
my $path=catfile('a','b');
my $unknown=decode_json(shift // '{}');
"#,
    );
    types(
        &r,
        &[
            ("$seen", "Str | Undef"),
            ("$next", "Int"),
            ("$answer", "Int"),
            ("$path", "Str"),
            ("$unknown", "Unchecked"),
        ],
    );
    let codes: Vec<_> = r.issues().iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        ["TypeMismatch", "UnknownField", "Unchecked"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn imports_and_local_definitions_take_priority() {
    let r = analyze("use JSON::PP (); my $x=decode_json('{}');");
    assert_eq!(r.issues()[0].code, "Unchecked");
    let r = analyze(
        "package File::Spec; sub catfile($class: Str,$x: Int): Int { $x } package main; my $local=File::Spec->catfile(42);",
    );
    types(&r, &[("$local", "Int")]);
    assert!(r.issues().is_empty(), "{:?}", r.issues());
}

#[test]
fn ambiguous_syntax_retries_keep_real_diagnostics() {
    let src = r#"use Error qw(:try);
my $tag='test';
$tag =~ s/
    (?: a   # a literal '@{' in a comment
    | b
    )//xg;
try { my $a: Int=1; } catch Local::Error with { my $bad: Int='wrong'; }
"#;
    let r = analyze(src);
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"],
        "{:?}",
        r.issues()
    );
    assert_eq!(r.issues()[0].span.start, src.find("'wrong'").unwrap());
    let malformed = analyze("try { foo(); } catch Local::Error with { bar(); }");
    assert!(malformed.issues().iter().any(|d| d.code == "Syntax"));
}

#[test]
fn builtin_mutations_are_distinct_from_methods_in_the_same_package() {
    let r = analyze(
        r#"
package Store;
sub delete { 'result' }
sub chomp { 'result' }
my %map=(cost=>21);
my $before=delete $map{cost};
my $method=Store->delete();
my $rec=+{name=>"tea\n"};
my $count=chomp $rec->{name};
my $method2=Store->chomp();
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$before", "Int | Undef"),
            ("$method", "Str"),
            ("$count", "Int"),
            ("$method2", "Str"),
        ],
    );
}

#[test]
fn unary_prototypes_preserve_scalar_context_and_result_fields() {
    let r = analyze(
        r#"
use JSON::PP qw(decode_json encode_json);
use constant OFFSET => 3;
my $text = '{"row":{"count":3}}';
my $doc = decode_json +$text;
my $n = $doc->{row}{count};
my $missing = $doc->{row}{other};
my $invalid = decode_json +[];
my $sum = OFFSET + 1;
my $explicit = decode_json('3') + 1;
my @items = (1,2);
my $encoded = encode_json(@items);
my $wrong = decode_json(@items);
sub copy_text($text: Str): Str { $text }
my $copy = copy_text +'ok';
sub offset(): Int { 3 }
my $total = offset + 1;
"#,
    );
    types(
        &r,
        &[
            ("$n", "Int"),
            ("$encoded", "Str"),
            ("$sum", "Int"),
            ("$explicit", "Int"),
            ("$total", "Int"),
            ("$copy", "Str"),
        ],
    );
    let errors: Vec<_> = r
        .issues()
        .iter()
        .filter(|d| d.code != "Unchecked")
        .map(|d| d.code)
        .collect();
    assert_eq!(
        errors,
        ["UnknownField", "TypeMismatch", "TypeMismatch"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn optional_path_base_is_distinct_from_required_path_and_nullable_result() {
    let r = analyze(
        r#"
use File::Spec;
use File::Spec::Functions qw(canonpath rel2abs);
my $base=$ARGV[0];
my $absolute=rel2abs('dir',$base);
my $relative=File::Spec->abs2rel('dir',undef);
my $empty=canonpath(undef);
my $maybe=File::Spec->canonpath($base);
my $defined=canonpath($base // '.');
my $wrong=rel2abs(undef,'dir');
my $invalid=rel2abs('dir',[]);
my $bad: Str=$maybe;
"#,
    );
    types(
        &r,
        &[
            ("$empty", "Undef"),
            ("$maybe", "Str | Undef"),
            ("$defined", "Str"),
            ("$absolute", "Str"),
            ("$relative", "Str"),
        ],
    );
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"; 3],
        "{:?}",
        r.issues()
    );
}

#[test]
fn canonical_path_depends_on_input_definedness() {
    let r = analyze(
        r#"
use File::Spec;
my $opaque = File::Spec->canonpath(plugin());
my $optional = File::Spec->canonpath($ARGV[0]);
my $checked = File::Spec->canonpath($ARGV[0] // die);
my $bad: Str = $optional;
my $invalid = File::Spec->canonpath([]);
"#,
    );
    types(
        &r,
        &[
            ("$opaque", "Unchecked"),
            ("$optional", "Str | Undef"),
            ("$checked", "Str"),
        ],
    );
    assert!(
        r.issues()
            .iter()
            .any(|d| d.message.contains("cannot verify Num | Str | Undef"))
    );
    assert_eq!(
        r.issues()
            .iter()
            .filter(|d| d.code == "TypeMismatch")
            .count(),
        2,
        "{:?}",
        r.issues()
    );
}
