use super::{analyze, types};

#[test]
fn frequency_table_separates_written_keys_and_unknown_lookups() {
    let r = analyze(
        r#"
my %freq; my $prior=$freq{a}; $freq{a}++; my $a=$freq{a};
for my $word (qw(red red blue)) { $freq{$word}++; }
for my $key (sort keys %freq) {my $count=$freq{$key};}
my $unknown=$freq{other};
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("%freq", "Hash<Int>"),
            ("$prior", "Undef"),
            ("$a", "Int"),
            ("$count", "Int"),
            ("$unknown", "Int | Undef"),
        ],
    );
}

#[test]
fn array_dereferences_preserve_mutability_and_check_nested_expressions() {
    let r = analyze(
        r#"
my $rec=+{items=>[]};
push @{$rec->{items}},42;
my @out=@{$rec->{items}};
my $ref: ArrayRef<Int>=[1,2];
push @{$ref},'x';
sub context {return wantarray ? @{ shift->{children} || return () } : scalar @{ shift->{children} || return 0 };}
my $n=scalar context();
"#,
    );
    types(&r, &[("@out", "Array<Int>"), ("$n", "Int")]);
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");

    let src = include_str!("../../fixtures/daily/config.pl");
    let bad = analyze(&src.replace("2,3", r#""a","b""#));
    assert_eq!(bad.issues().len(), 1, "{:?}", bad.issues());
    assert_eq!(bad.issues()[0].code, "TypeMismatch");
}

#[test]
fn unknown_field_fixes_require_a_unique_close_match() {
    for (key, fix) in [
        ("prcie", true),
        ("pric", true),
        ("priice", true),
        ("prixe", true),
        ("size", false),
        ("free", false),
    ] {
        let r = analyze(&format!(
            "my $p=+{{ price=>1, site=>1, side=>1 }};my $v=$p->{{{key}}};"
        ));
        assert_eq!(r.issues().len(), 1, "{key}: {:?}", r.issues());
        assert_eq!(r.issues()[0].code, "UnknownField");
        assert_eq!(
            r.issues()[0].fix.as_ref().map(|e| e.replacement.as_str()),
            fix.then_some("price"),
            "{key}"
        );
    }
}

#[test]
fn fresh_containers_use_the_unique_compatible_union_arm() {
    let r = analyze(
        r#"
sub submit($item: HashRef<Int> | ArrayRef<Int>): Int { 1 }
submit(+{x => 1});
submit([2]);
submit(+{x => 'wrong'});
submit(['wrong']);
submit(3);
"#,
    );
    assert_eq!(r.issues().len(), 3, "{:?}", r.issues());
    assert!(r.issues().iter().all(|i| i.code == "TypeMismatch"));
}

#[test]
fn computed_hash_stores_preserve_values_but_not_key_presence() {
    let r = analyze(
        r#"
my $map;
for my $key (qw(east west)) { $map->{$key} = 42 }
my $seen = $map;
my $value = $map->{unknown};
my $empty;
for my $key (qw()) { $empty=42 }
my $maybe=$empty;
my $early;
for my $key (qw(red green)) { last if $key eq 'red'; $early='ok' }
my $possible=$early;
my $bad: Str = $map->{west} // 0;
"#,
    );
    types(
        &r,
        &[
            ("$seen", "HashRef<Int>"),
            ("$value", "Int | Undef"),
            ("$maybe", "Int | Undef"),
            ("$possible", "Str | Undef"),
        ],
    );
    assert_eq!(
        r.issues()
            .iter()
            .filter(|d| d.code == "TypeMismatch")
            .count(),
        1,
        "{:?}",
        r.issues()
    );
}

#[test]
fn object_defaults_probe_only_optional_storage() {
    let r = analyze(
        r#"
package Local;
sub new {
    my $class=shift;
    my $obj=bless +{id=>1},$class;
    my $label=$obj->{label} || 'default';
    my $other=($obj->{label} or 'other');
    my $count=$obj->{limit} // 7;
    my $required=$obj->{missing};
    return $obj;
}
my $raw=+{id=>1};
my $typo=$raw->{di} // 0;
sub typed($obj: +{ id: Int }): Int { $obj->{di} // 0 }
"#,
    );
    types(
        &r,
        &[("$label", "Str"), ("$other", "Str"), ("$count", "Int")],
    );
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["UnknownField", "UnknownField", "UnknownField", "Unchecked"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn nested_dynamic_write_adds_an_optional_shape() {
    let r = analyze(
        r#"
my $map;
my $group='east';
$map->{$group} = +{ id => 1 };
my $key = 'mode';
$map->{$group}{options}{$key} = 'safe';
my $id=$map->{$group}{id};
my $opts=$map->{$group}{options};
my $typo=$map->{$group}{optoins};
"#,
    );
    types(
        &r,
        &[("$id", "Int | Undef"), ("$opts", "HashRef<Str> | Undef")],
    );
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["UnknownField"]
    );
}

#[test]
fn optional_field_reads_preserve_class_evidence() {
    let r = analyze(
        r#"
package Test::Builder;
sub retrieve {
    my $self = shift;
    my $direct = $self->{Hub};
    my $fallback = $self->{Hub} || $self->ctx->hub;
    my $required = $self->{Hub} || return;
}
"#,
    );
    types(
        &r,
        &[
            ("$direct", "Object<Test2::Hub>"),
            ("$fallback", "Object<Test2::Hub>"),
            ("$required", "Object<Test2::Hub>"),
        ],
    );
}

#[test]
fn nested_writes_preserve_blessing_across_aliases() {
    let r = analyze(
        r#"
package Parcel;
sub price { return 42; }
sub total {
    my ($key) = @_;
    my $self = bless +{}, "Parcel";
    my $alias = $self;
    $alias->{items}{$key} = 3;
    my $after = $self->price;
    my $other = $alias->price;
}
"#,
    );
    types(&r, &[("$after", "Int"), ("$other", "Int")]);
}

#[test]
fn reading_a_populated_hash_does_not_make_later_statements_unreachable() {
    let r = analyze(
        r#"
sub populate {
    my ($schema, @keys) = @_;
    my %tables;
    for my $key (@keys) {
        next if $tables{$key};
        $tables{$key}{source} = $key;
        $tables{$key}{object} = 'entry';
    }
    for my $key (keys %tables) {
        $schema->add_table($tables{$key}{object});
        my $bad = [] + 1;
    }
}
"#,
    );
    types(&r, &[("$bad", "Num")]);
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"]
    );
}

#[test]
fn each_success_removes_only_exhaustion_padding() {
    let r = analyze(
        r#"
my %rows = (a => [1,2], b => ['text']);
while (my ($key, $values) = each %rows) {
    my ($head, $next, @rest) = @$values;
    my $bad = $next->{field};
}
my %nullable = (name => 'abc', empty => undef);
while (my ($label, $item) = each %nullable) { my $maybe = $item; }
my @words = qw(one two);
my ($ix, $word);
while (($ix, $word) = each @words) { my $index=$ix; my $inside=$word; }
my $after = $word;
my ($i,$unconditional) = each @words;
my $repeat;
if (($ix, $repeat, $repeat) = each @words) { my $last = $repeat; }
"#,
    );
    types(
        &r,
        &[
            ("$head", "Int | Str | Undef"),
            ("$next", "Int | Str | Undef"),
            ("@rest", "Array<Int | Str>"),
            ("$maybe", "Str | Undef"),
            ("$index", "Int"),
            ("$inside", "Str"),
            ("$after", "Str | Undef"),
            ("$unconditional", "Str | Undef"),
            ("$last", "Undef"),
        ],
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
}
