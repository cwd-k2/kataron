use kataron::{Report, Workspace};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn analyze(src: &str) -> Report {
    let mut w = Workspace::default();
    w.insert("daily.pl", src.to_owned());
    w.analyze().remove("daily.pl").unwrap()
}

fn types(r: &Report, expected: &[(&str, &str)]) {
    for &(name, ty) in expected {
        let s = r
            .symbols()
            .iter()
            .find(|s| s.name == name && s.declaration)
            .unwrap_or_else(|| panic!("no declaration for {name}"));
        assert_eq!(s.notation(), ty, "{name}");
    }
}

#[test]
fn scripts_pass_strict_and_plain_scripts_run_without_xs() {
    let checked = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("check")
        .args([
            "--strict",
            "--types",
            "--json",
            "--no-project-rules",
            "tests/fixtures/daily",
            "example/daily",
        ])
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert!(checked.status.success(), "{json}");
    assert_eq!(json["unchecked"], 0);
    assert_eq!(json["files"], 19);
    assert!(
        json["types"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| !s["type"].as_str().unwrap().contains("Unchecked")),
        "{json}"
    );
    for (name, args, input, expected) in [
        ("lines", vec!["tests/fixtures/daily/in.tsv"], "", "2\n"),
        ("sum", vec![], "a\t2\nb\tbogus\nbad\nc\t3\n", "5\n"),
        ("count", vec![], "", "blue 1\nred 2\n"),
        ("squares", vec![], "", "4,16\n"),
        ("date", vec!["2025-08-14"], "", "2026-08-14\n"),
        ("port", vec![], "", "8081\n"),
        ("port", vec!["1234"], "", "1235\n"),
        ("options", vec![], "", "11\n"),
        ("options", vec!["--limit", "21"], "", "22\n"),
        ("config", vec![], "", "5\n"),
        ("path", vec![], "", "data/log.txt\n"),
    ] {
        let mut child = Command::new("perl")
            .arg(format!("tests/fixtures/daily/{name}.pl"))
            .args(args)
            .env("KATARON_BIN", "must-not-run")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{name}: {result:?}"
        );
        assert_eq!(
            String::from_utf8(result.stdout).unwrap().replace('\\', "/"),
            expected,
            "{name}"
        );
    }
}

#[test]
fn stream_context_and_cli_inputs() {
    let r = analyze(
        r#"
my $one=<STDIN>; my @lines=readline(STDIN);
while (<>) { my $topic=$_; }
while (my $row=<STDIN>) { my $in=$row; }
my $head=shift; my $next=shift @ARGV // 'default';
my $arg=$ARGV[0];
{ sub local_sub {my $value=shift; return $value;} }
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$one", "Str | Undef"),
            ("@lines", "Array<Str>"),
            ("$topic", "Str"),
            ("$in", "Str"),
            ("$head", "Str | Undef"),
            ("$next", "Str"),
            ("$arg", "Str | Undef"),
            ("$value", "T1"),
        ],
    );
    let r = analyze("sub read_row[Pure](): Str { <STDIN> // '' }");
    assert!(!r.issues().is_empty());
}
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
fn match_variables_are_local_to_the_success_path() {
    let r = analyze(
        r#"
my $line='42-x';
if ($line =~ /^(\d+)-([a-z]+)(!)?$/){
 my ($number,$text,$opt)=($1,$2,$3);
 my $a=$number+1;
 my $bad=$text+1;
}
my $outside=$1;
while (<STDIN>) {next unless /^(\d+)$/;my $after=$1;}
my ($id,$tag)=$line =~ /^(\d+)-(\w+)$/;
"#,
    );
    types(
        &r,
        &[
            ("$number", "Str"),
            ("$text", "Str"),
            ("$opt", "Str | Undef"),
            ("$outside", "Unchecked"),
            ("$after", "Str"),
            ("$tag", "Str | Undef"),
        ],
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
}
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
fn successful_open_defines_the_handle_and_readline_can_reach_eof() {
    let r = analyze("open my $fh,'<','input' or die $!; my $live=$fh; my $line=<$fh>; close $fh;");
    types(
        &r,
        &[
            ("$fh", "IO::Handle | Undef"),
            ("$live", "IO::Handle"),
            ("$line", "Str | Undef"),
        ],
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
}

#[test]
fn sibling_inputs_follow_calls_instead_of_declaration_order() {
    let src = r#"{
        my $offset;
        sub consume {my $got=$offset; return $offset+1;}
        sub forward {consume();}
        sub start {$offset=1;forward();}
        my $after=$offset;
    }"#;
    let r = analyze(src);
    types(&r, &[("$got", "Int"), ("$after", "Undef")]);
    let bad = analyze(&src.replace("my $after", "sub uninitialized {forward();} my $after"));
    types(&bad, &[("$got", "Int | Undef")]);
    assert!(bad.issues().iter().any(|i| i.code == "TypeMismatch"));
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

    let src = include_str!("fixtures/daily/config.pl");
    let bad = analyze(&src.replace("2,3", r#""a","b""#));
    assert_eq!(bad.issues().len(), 1, "{:?}", bad.issues());
    assert_eq!(bad.issues()[0].code, "TypeMismatch");
}

#[test]
fn optional_inputs_need_validation_before_use() {
    let r = analyze(
        r#"
use File::Spec;
my ($pid,$tid)=<STDIN>;
my $match=$pid == $$;
my $path=File::Spec->catfile("dir",shift);
my $line='x';
if ($line =~ /^(\d+)?x$/){my $optional: Str=$1;}
"#,
    );
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch"; 3],
        "{:?}",
        r.issues()
    );
}

#[test]
fn the_typed_examples_reject_bad_inputs() {
    let cases = [
        (
            include_str!("../example/daily/count.pl"),
            "$freq{$word}++;",
            "$freq{$word}='wrong';",
        ),
        (
            include_str!("../example/daily/squares.pl"),
            "square($_)",
            "square('bad')",
        ),
        (
            include_str!("../example/daily/options.pl"),
            "limit=i",
            "limit=s",
        ),
        (
            include_str!("../example/daily/config.pl"),
            "[2,3]",
            r#"[2,"bad"]"#,
        ),
        (
            include_str!("../example/daily/lines.pl"),
            "count_lines($path);",
            "count_lines(1);",
        ),
        (
            include_str!("../example/daily/path.pl"),
            "log_path('data')",
            "log_path(42)",
        ),
        (
            include_str!("../example/daily/sum.pl"),
            "int($value)",
            "'bad'",
        ),
        (
            include_str!("../example/daily/date.pl"),
            "return undef",
            "return 0",
        ),
        (
            include_str!("../example/daily/port.pl"),
            "int($arg)",
            "'bad'",
        ),
    ];
    for (src, old, new) in cases {
        assert_eq!(src.matches(old).count(), 1);
        let r = analyze(&src.replace(old, new));
        assert!(
            r.issues().iter().any(|d| d.code == "TypeMismatch"),
            "{new}: {:?}",
            r.issues()
        );
    }
}

#[test]
fn binary_fields_follow_length_checks_and_call_context() {
    let r = analyze(
        r#"
my ($one,$two)=unpack("vv","12");
my $short=unpack("V","12");
my ($smaller)=unpack("VC","X");
my $cmd=shift;
my $long=unpack("V",$cmd);
my $single=scalar unpack("CC","12");
my @all=unpack("C*","abc");
my @hex=unpack("(H2)*","abc");
sub guarded($data: Str): Int {die "short" if length $data < 6;return unpack("N",substr($data,2,4));}
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$one", "Int"),
            ("$two", "Undef"),
            ("$short", "Undef"),
            ("$smaller", "Int"),
            ("$long", "Int | Undef"),
            ("$single", "Int"),
            ("@all", "Array<Int>"),
            ("@hex", "Array<Str>"),
        ],
    );
    let bad = analyze(
        r#"my $format = shift; my $input=shift;
my $dynamic=unpack($format,$input);
my $invalid=unpack("V","X")+1;
if (length $input >= 4) { $input = 'x'; my $n: Int = unpack("V",$input); }"#,
    );
    assert_eq!(
        bad.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["Unchecked", "TypeMismatch", "TypeMismatch"],
        "{:?}",
        bad.issues()
    );
}

#[test]
fn decimal_evidence_only_satisfies_inferred_numeric_demand() {
    let r = analyze(
        r#"
sub inferred { my ($n)=@_; $n+1 }
sub explicit($n: Num): Num { $n+1 }
my $arg=shift;
die unless $arg =~ /^\d+$/;
my $ok=inferred($arg);
my $bad=explicit($arg);
$arg="abc"; my $wrong=inferred($arg);
"#,
    );
    types(&r, &[("$ok", "Num")]);
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["TypeMismatch", "TypeMismatch"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn counted_array_initialization_excludes_holes_and_larger_bounds() {
    let r = analyze(
        r#"
my @counts; my $i;
for ($i=0;$i<32;$i++){$counts[$i]=0;}
$counts[0]=1;
for ($i=0;$i<32;$i++){my $value=$counts[$i];}
for ($i=0;$i<33;$i++){my $outside=$counts[$i];}
my @holes;
for ($i=0;$i<32;$i++){$holes[$i]=1 if $i%2;}
my $missing=$holes[8];
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$value", "Int"),
            ("$outside", "Int | Undef"),
            ("$missing", "Int | Undef"),
        ],
    );
}

#[test]
fn standard_io_and_commands_preserve_effects_and_dispatch() {
    let r = analyze(
        r#"
use IO::File;
my $f=IO::File->new("data") or die;
my $n=$f->tell;my $ok=$f->seek(0,0);
my $code=system("echo","hi");
my $printed=printf "%d",1;
package Local;
sub system($n: Int): Str { 'ok' }
my $s=system(123);
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$n", "Int"),
            ("$ok", "Bool"),
            ("$code", "Int"),
            ("$printed", "Bool"),
            ("$s", "Str"),
        ],
    );
    let bad = analyze("sub child[Pure](): Int {system('command')}");
    assert!(!bad.issues().is_empty());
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
fn scalar_constants_keep_package_identity_and_compose() {
    let r = analyze(
        r#"
use constant MASK => (1 << 4);
use constant BOTH => MASK | 2;
package Other;
use constant MASK => "blue";
my $own=MASK;
my $main=::MASK;
my $combined=main::BOTH();
package main;
my $again=MASK;
my $wrong: Str=BOTH;
"#,
    );
    types(
        &r,
        &[
            ("$own", "Str"),
            ("$main", "Int"),
            ("$combined", "Int"),
            ("$again", "Int"),
        ],
    );
    assert_eq!(
        r.issues().iter().map(|i| i.code).collect::<Vec<_>>(),
        ["TypeMismatch"],
        "{:?}",
        r.issues()
    );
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
fn checkout_modules_pass_strict_and_preserve_the_boundary() {
    let status = Command::new(env!("CARGO_BIN_EXE_kataron"))
        .arg("check")
        .args(["--strict", "--no-project-rules", "example/checkout"])
        .status()
        .unwrap();
    assert!(status.success());
    let mut w = Workspace::default();
    w.insert(
        "Pricing.pm",
        include_str!("../example/checkout/lib/Pricing.pm").to_string(),
    );
    w.insert(
        "quote.pl",
        include_str!("../example/checkout/quote.pl")
            .replace("quote($item, $qty)", "quote($item, $sku)"),
    );
    let r = w.analyze();
    assert!(
        r["quote.pl"]
            .issues()
            .iter()
            .any(|d| d.code == "TypeMismatch" && d.message.contains("expected Int, got Str"))
    );
}

#[test]
fn constant_lists_have_distinct_scalar_and_list_results() {
    let r = analyze(
        r#"
use constant PAIR => 'MUG', 1800;
use constant COLORS => qw(red blue);
use constant { FIRST => 'a', SECOND => 2 };
my ($sku,$price)=PAIR;
my $n=PAIR();
my ($a,$b)=COLORS;
my $name=FIRST;
my $two=SECOND;
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$sku", "Str"),
            ("$price", "Int"),
            ("$n", "Int"),
            ("$a", "Str"),
            ("$b", "Str"),
            ("$name", "Str"),
            ("$two", "Int"),
        ],
    );
}

#[test]
fn lookup_sites_and_reassignments_keep_their_own_types() {
    let src = r#"my $p = +{ item => +{ price => 1800, sku => 'MUG' } };
my $x;
$x = $p->{item}{price};
my $before = $x;
$x = $p->{item}{sku};
my $after = $x;
my $present = exists $p->{item}{sku};
my $blank = !$p->{item}{sku};
my $known = defined $p->{item}{sku};
"#;
    let r = analyze(src);
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    let uses: Vec<_> = src
        .match_indices("$x")
        .map(|(pos, _)| r.at(pos).unwrap().notation())
        .collect();
    assert_eq!(uses, ["Undef", "Int", "Int", "Str", "Str"]);
    types(
        &r,
        &[
            ("$before", "Int"),
            ("$after", "Str"),
            ("$present", "Bool"),
            ("$blank", "Bool"),
            ("$known", "Bool"),
        ],
    );
    for (expr, expected) in [
        ("$p->{item}", "+{ price: Int, sku: Str }"),
        ("$p->{item}{sku}", "Str"),
    ] {
        for (start, _) in src.match_indices(expr) {
            let mut seen = r
                .expressions()
                .iter()
                .filter(|(span, _)| *span == (start..start + expr.len()));
            assert_eq!(seen.next().unwrap().1.notation(), expected);
            assert!(seen.next().is_none(), "duplicate evaluation of {expr}");
        }
    }
}

#[test]
fn direct_positions_specialize_per_call_without_a_signature() {
    let r = analyze(
        r#"
sub pack_item { return {sku => $_[0], count => $_[1]} }
sub duplicate { [$_[1], $_[1]] }
sub other { return {sku => $_->[0]} }
sub dynamic { return {sku => $_[$i]} }
sub huge { return {sku => $_[999999999]} }
my $cost = pack_item('tea', 2)->{count};
my $name = pack_item(2, 'tea')->{count};
my $empty = pack_item('tea')->{count};
my $copy = duplicate(1, 'tea');
my $topic = other(42)->{sku};
my $unknown = dynamic(42)->{sku};
my $outside = huge(42)->{sku};
"#,
    );
    types(
        &r,
        &[
            ("$cost", "Int"),
            ("$name", "Str"),
            ("$empty", "Undef"),
            ("$copy", "ArrayRef<Str>"),
            ("$topic", "Unchecked"),
            ("$unknown", "Unchecked"),
            ("$outside", "Unchecked"),
        ],
    );
}

#[test]
fn constant_expressions_stay_static_and_local_bindings_restore_outer_slots() {
    let r = analyze(
        r#"
use constant LINUX => $^O eq 'linux';
use constant POS => $] >= 5.036 ? 1 : -1;
use constant DEF => $ENV{APP_STAGE} // 'dev';
use constant BAD => run_now();
my $flag = LINUX; my $direction=POS; my $stage=DEF; my $bad=BAD;
our $x = 'outer'; our $y = 1;
{
    local ($x,$y) = ($y,$x);
    my $ix=$x; my $iy=$y;
    { local $x; my $nx=$x; }
    my $ox=$x;
    local ($@, $!);
}
my $after=$x; my $after2=$y;
"#,
    );
    types(
        &r,
        &[
            ("$flag", "Bool"),
            ("$direction", "Int"),
            ("$stage", "Str"),
            ("$bad", "Unchecked"),
            ("$ix", "Int"),
            ("$iy", "Str"),
            ("$nx", "Undef"),
            ("$ox", "Int"),
            ("$after", "Str"),
            ("$after2", "Int"),
        ],
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert!(r.issues()[0].message.contains("constant initializer"));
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
my $rec={name=>"tea\n"};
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
fn fresh_containers_use_the_unique_compatible_union_arm() {
    let r = analyze(
        r#"
sub submit($item: HashRef<Int> | ArrayRef<Int>): Int { 1 }
submit({x => 1});
submit([2]);
submit({x => 'wrong'});
submit(['wrong']);
submit(3);
"#,
    );
    assert_eq!(r.issues().len(), 3, "{:?}", r.issues());
    assert!(r.issues().iter().all(|i| i.code == "TypeMismatch"));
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
fn literal_and_command_input_have_different_effects_and_contexts() {
    let r = analyze(
        r#"
my $literal=<<'END';
some text
END
my $output=qx(command);
my @lines=qx(command);
my $shell=<<`CMD`;
command
CMD
"#,
    );
    types(
        &r,
        &[
            ("$literal", "Str"),
            ("$output", "Str | Undef"),
            ("@lines", "Array<Str>"),
            ("$shell", "Str | Undef"),
        ],
    );
    let bad = analyze("sub run[Pure](): Str { qx(command) // '' }");
    assert!(!bad.issues().is_empty());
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
fn object_defaults_probe_only_optional_storage() {
    let r = analyze(
        r#"
package Local;
sub new {
    my $class=shift;
    my $obj=bless {id=>1},$class;
    my $label=$obj->{label} || 'default';
    my $count=$obj->{limit} // 7;
    my $required=$obj->{missing};
    return $obj;
}
my $raw={id=>1};
my $typo=$raw->{di} // 0;
sub typed($obj: +{ id: Int }): Int { $obj->{di} // 0 }
"#,
    );
    types(&r, &[("$label", "Str"), ("$count", "Int")]);
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["UnknownField", "UnknownField", "UnknownField", "Unchecked"],
        "{:?}",
        r.issues()
    );
}

#[test]
fn partial_signature_preserves_demands_and_specializes_each_call() {
    let r = analyze(
        r#"
package TextReader;
sub row($self, $id: Int): Str { 'ok' }
package NumberReader;
sub row($self, $id: Str): Int { 1 }
package main;
sub fetch($source, $id: Int) { $source->row($id) }
my $reader = bless {}, 'TextReader';
my $other = bless {}, 'NumberReader';
my $text = fetch($reader, 1);
my $number = fetch($other, 2);
my $bad: Int = fetch($reader, 3);
my $dynamic = fetch(shift, 4);
"#,
    );
    types(
        &r,
        &[
            ("$text", "Str"),
            ("$number", "Int"),
            ("$dynamic", "Unchecked"),
        ],
    );
    let issues = r.issues();
    assert_eq!(
        issues.iter().filter(|d| d.code == "TypeMismatch").count(),
        2,
        "{issues:?}"
    );
    for message in [
        "required row argument 1",
        "initializer: expected Int, got Str",
        "supports row/1",
    ] {
        assert!(
            issues.iter().any(|d| d.message.contains(message)),
            "{issues:?}"
        );
    }
}

#[test]
fn command_status_refines_only_the_matching_capture() {
    let source = r#"
sub collect {
    chomp(my $first = qx(read));
    push @ARGV, $first if $? == 0;
    my $second = qx(other);
    if (!$?) { my $seen = $second }
    my $stale = qx(read);
    system('other');
    push @ARGV, $stale if $? == 0;
    my $failed = qx(read);
    push @ARGV, $failed if $? != 0;
    my $last = qx(read);
    push @ARGV, $last unless $?;
}
"#;
    let r = analyze(source);
    types(&r, &[("$first", "Str | Undef"), ("$seen", "Str")]);
    let errors: Vec<_> = r.issues().iter().map(|d| &source[d.span.clone()]).collect();
    assert_eq!(errors, ["$stale", "$failed"], "{:?}", r.issues());
}

#[test]
fn nested_dynamic_write_adds_an_optional_shape() {
    let r = analyze(
        r#"
my $map;
my $group='east';
$map->{$group} = { id => 1 };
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
    my $self = bless {}, "Parcel";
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

#[test]
fn only_absent_scalar_slots_are_padded() {
    let r = analyze(
        r#"
sub extract($items: ArrayRef<Int>, $optional: ArrayRef<Int | Undef>) {
    my ($one, @more) = @$items;
    my ($two, @rest) = @$optional;
    my $bad: Str = $more[0] // 0;
}
"#,
    );
    types(
        &r,
        &[
            ("$one", "Int | Undef"),
            ("@more", "Array<Int>"),
            ("$two", "Int | Undef"),
            ("@rest", "Array<Int | Undef>"),
        ],
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
}

#[test]
fn quoted_words_preserve_numeric_evidence_per_position() {
    let r = analyze(
        r#"
my ($m, $s, $n) = qw(-2 none 0);
my $ok = $m - $n;
my $bad = $s - $n;
$m = 'missing';
my $changed = $m + 1;
my ($tag, $value) = ('x', qw(4));
my $count = $value + 1;
my $contract: Int = $value;
"#,
    );
    types(
        &r,
        &[
            ("$m", "Str"),
            ("$s", "Str"),
            ("$n", "Str"),
            ("$value", "Str"),
        ],
    );
    assert_eq!(r.issues().len(), 3, "{:?}", r.issues());
    assert!(r.issues().iter().all(|d| d.code == "TypeMismatch"));
}

#[test]
fn defined_input_specializes_only_the_guarded_exit() {
    let r = analyze(
        r#"
sub label { my ($x,$n)=@_; return unless defined $x; return "x" }
my $first = label(0, 5);
my $second = label(undef, 4);
my $third = label(shift, 4);
my $v = 1; my $late = label($v, $v=undef);
sub also { my ($x)=@_; return unless defined $x; return undef if $x; return "x" }
my $still = also(10);
sub off { my ($x) = @_; $x = undef; return unless defined $x; return "x" }
my $no = off(0);
sub rerun { my $v=shift; return unless defined $v; 'yes' }
my $copy=rerun(0);
my $missing=rerun();
my $bad: Int=label('ok', 2);
"#,
    );
    types(
        &r,
        &[
            ("$first", "Str"),
            ("$copy", "Str"),
            ("$second", "Str | Undef"),
            ("$third", "Str | Undef"),
            ("$still", "Str | Undef"),
            ("$late", "Str | Undef"),
            ("$no", "Str | Undef"),
            ("$missing", "Str | Undef"),
        ],
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
}

#[test]
fn uncertain_dereferences_cannot_supply_a_list_of_one_reference() {
    let r = analyze(
        r#"
my %rows = (full => [1], empty => undef);
while (my ($k, $items) = each %rows) {
    my ($first, @tail) = @$items;
    next unless defined $items;
    my ($known, @others) = @$items;
}
"#,
    );
    types(
        &r,
        &[
            ("$first", "Unchecked"),
            ("@tail", "Array<Unchecked>"),
            ("$known", "Int | Undef"),
            ("@others", "Array<Int>"),
        ],
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "Unchecked");
}

#[test]
fn unknown_list_length_and_definite_missing_arguments_stay_distinct() {
    let r = analyze(
        r#"
sub expand($r: ArrayRef<Int> | Undef) { @$r }
sub need($n: Num) { $n + 1 }
my ($first, $second, $third) = expand([1,2,3]);
need($third);
my ($a, $b, $short) = (1,2);
need($short);
need([]);
"#,
    );
    types(&r, &[("$third", "Unchecked"), ("$short", "Undef")]);
    assert_eq!(
        r.issues().iter().map(|d| d.code).collect::<Vec<_>>(),
        ["Unchecked", "Unchecked", "TypeMismatch", "TypeMismatch"]
    );
}

#[test]
fn forwarded_guards_follow_positions_and_require_a_single_exit() {
    let r = analyze(
        r#"
package Lookup;
sub label { my ($tag,$key)=@_; return unless defined $key; return 'text' }
sub inverse { my ($key)=@_; return if !defined $key; 'text' }
sub block { my $key=shift; unless (defined $key) { return undef } 'text' }
sub positive { my $key=shift; return if defined $key; 'text' }
sub other { my $key=shift; unless (defined $key) { return } else { return undef if $key } 'text' }
package Bridge;
sub forward { my ($id,$extra)=@_; return Lookup::label('tag',$id) }
sub twice { my ($unused,$value)=@_; Bridge::forward($value, 0) }
sub rewrite { my $id=shift; $id=undef; Lookup::label('tag',$id) }
sub alternative { my $id=shift; return undef if $id; Lookup::label('tag',$id) }
sub missing { my $id=shift; Lookup::label($id) }
package main;
my $a=Bridge::forward(0, 1);
my $b=Bridge::twice(undef, '');
my $c=Bridge::twice(0, undef);
my $d=Bridge::forward(shift, 0);
my $e=Bridge::rewrite(0);
my $f=Bridge::alternative(1);
my $g=Bridge::missing(1);
my $h=Lookup::inverse('');
my $i=Lookup::block(0);
my $j=Lookup::positive(0);
my $k=Lookup::other('yes');
my $bad: Int=Bridge::twice(undef, 3);
"#,
    );
    types(
        &r,
        &[
            ("$a", "Str"),
            ("$b", "Str"),
            ("$h", "Str"),
            ("$i", "Str"),
            ("$c", "Str | Undef"),
            ("$d", "Str | Undef"),
            ("$e", "Str | Undef"),
            ("$f", "Str | Undef"),
            ("$g", "Str | Undef"),
            ("$j", "Str | Undef"),
            ("$k", "Str | Undef"),
        ],
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
}

#[test]
fn guard_specialization_needs_an_unambiguous_argument_slot() {
    let r = analyze(
        r#"
sub label {my ($tag,$key)=@_; return unless defined $key; 'text'}
sub absent {return unless shift; 'tag'}
my $nested = label(undef, (undef,1));
my $short = label(absent(0), 1);
my $zero = label('tag', 0);
my $v=1;
sub first {my ($key,$other)=@_; return unless defined $key; 'text'}
my $write = first($v, ($v=undef, 2));
sub need($a: Int,$b: Int,$c: Int) { $c }
need(1, ('bad',3));
"#,
    );
    types(
        &r,
        &[
            ("$nested", "Str | Undef"),
            ("$short", "Str | Undef"),
            ("$zero", "Str"),
            ("$write", "Str | Undef"),
        ],
    );
    assert_eq!(r.issues().len(), 1, "{:?}", r.issues());
    assert_eq!(r.issues()[0].code, "TypeMismatch");
}

// Generate ordinary Perl only. Compare declared scalar result types with the
// interpreter, including false-but-defined inputs and reversed guard polarity.
#[test]
fn guarded_scalar_fragment_agrees_with_perl() {
    for (guard, defined_guard) in [
        ("return unless defined $x", true),
        ("return undef unless defined $x", true),
        ("return if !defined $x", true),
        ("unless (defined $x) { return }", true),
        ("return unless $x", false),
        ("return if defined $x", false),
    ] {
        let mut source = format!(
            "sub leaf {{my ($x)=@_; {guard}; 'v'}}\n\
             sub flip {{my ($tag,$x)=@_; return leaf($x)}}\n\
             sub via {{my $x=shift; flip(9,$x)}}\n"
        );
        let mut checks = vec![];
        for arg in ["undef", "0", "''", "'ok'"] {
            for call in [
                format!("leaf({arg})"),
                format!("flip(9,{arg})"),
                format!("via({arg})"),
            ] {
                let var = format!("$r{}", checks.len());
                source.push_str(&format!("my {var}={call};\n"));
                checks.push((var, defined_guard && arg != "undef"));
            }
        }
        let report = analyze(&source);
        assert!(report.issues().is_empty(), "{guard}: {:?}", report.issues());
        for (var, _) in &checks {
            source.push_str(&format!("print defined({var}) ? {var} : '-';\n"));
        }
        let run = Command::new("perl").args(["-e", &source]).output().unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(run.stdout.len(), checks.len());
        for ((var, certain), observed) in checks.iter().zip(run.stdout) {
            let ty = if *certain { "Str" } else { "Str | Undef" };
            types(&report, &[(var, ty)]);
            assert!(
                observed == b'v' || (!certain && observed == b'-'),
                "{guard}: {var} as {ty}"
            );
        }
    }
}

#[test]
fn aggregate_text_conversions_are_visible_without_inventing_a_string_contract() {
    let r = analyze(
        r#"
sub parse { my ($s)=@_; my @parts=split /,/, $s; return 1 }
sub bridge { my ($tag,$value)=@_; parse($value) }
sub matches { my $s=shift; $s =~ /^a/ && $s =~ s/a/b/; 1 }
my $ok=bridge('x', 'a,b');
my $number=parse(42);
my $a=bridge('x', []);
my $b=matches(+{});
my $file=[]; die unless -f $file;
"#,
    );
    types(
        &r,
        &[
            ("$ok", "Int"),
            ("$number", "Int"),
            ("$a", "Int"),
            ("$b", "Int"),
        ],
    );
    let issues = r.issues();
    assert_eq!(issues.len(), 3, "{issues:?}");
    for (issue, op) in issues.iter().zip(["split", "pattern", "file test"]) {
        assert_eq!(issue.code, "Unchecked");
        assert!(issue.message.contains(op), "{issue:?}");
    }
}

#[test]
fn conversion_observations_do_not_cross_guards_writes_or_explicit_coercion() {
    let r = analyze(
        r#"
sub safe { my $x=shift; return 0 if ref $x; my @v=split /,/, $x; 1 }
sub edited { my $x=shift; $x="abc"; $x =~ /c/; 1 }
sub branch { my ($flag,$x)=@_; if ($flag) { my @v=split /,/, $x; } 1 }
sub short { my ($flag,$x)=@_; $flag && $x =~ /a/; 1 }
sub explicit_text { my $x=shift; my @v=split /,/, "$x"; 1 }
sub check_parts { my $s=shift; my @p=split /,/, $s; 1 }
safe([]); edited([]); branch(0,[]); short(0,[]); explicit_text([]);
my $ref=[]; check_parts("$ref"); check_parts(0); check_parts('');
my @nested = ([], []); my @parts = split /,/, scalar @nested;
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
}

#[test]
fn only_unchanged_whole_arguments_carry_fixed_contracts() {
    let r = analyze(
        r#"
sub target($name: Str): Str { $name }
sub numeric($n: Num): Num { $n }
sub forward { return target(@_) }
sub chain { forward(@_) }
sub number { numeric(@_) }
sub shifted { shift; return target(@_) }
sub alternate { return 'fallback' if $_[0]; return target(@_) }
my $ok=chain('abc');
my $bad=chain([]);
my $extra=forward('x', 2);
my $missing=forward();
my $text=number('123');
my $drop=shifted([], 'abc');
my $branch=alternate([]);
"#,
    );
    types(&r, &[("$ok", "Str")]);
    let errors: Vec<_> = r
        .issues()
        .iter()
        .filter(|d| d.code != "Unchecked")
        .map(|d| d.code)
        .collect();
    assert_eq!(
        errors,
        [
            "TypeMismatch",
            "ArityMismatch",
            "ArityMismatch",
            "TypeMismatch"
        ],
        "{:?}",
        r.issues()
    );
}

#[test]
fn split_and_file_tests_take_the_scalar_arm_of_contextual_producers() {
    let r = analyze(
        r#"
sub lines { my $fh=shift; return do { local $/; <$fh> } }
sub trace { my ($output,$fh)=@_; if ($output) { return; } else { return lines($fh); } }
my @a=split /,/, trace(0, *STDIN);
my @b=split /,/, lines(*STDIN);
my @c=split /,/, <STDIN>;
my @d=split /,/, qx{echo foo};
my $e=-f qx{echo foo};
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(&r, &[("@a", "Array<Str>"), ("@d", "Array<Str>")]);
}

#[test]
fn map_outputs_retain_their_own_sites_and_uncertainty() {
    let src = r#"
sub take($ids: ArrayRef<Int>): Int { 1 }
sub give { my $x=shift; take([map { $_ ? $x : [] } 1,2]); }
take([map { 3; (1, [], 4) } 1,2]);
take([map { 1; $_ ? 1 : [] } 1,2]);
take([map { [] } ()]);
take([map { $_ ? () : (1,2) } 1,2]);
take([map { ('a',3) } 1,2]);
take([grep { [] } 1,2]);
"#;
    let r = analyze(src);
    let sites = r
        .issues()
        .iter()
        .map(|d| (d.code, &src[d.span.clone()]))
        .collect::<Vec<_>>();
    assert_eq!(
        sites,
        [
            ("Unchecked", "$x"),
            ("TypeMismatch", "[]"),
            ("TypeMismatch", "[]"),
            ("TypeMismatch", "[]"),
            ("TypeMismatch", "'a'")
        ],
        "{:?}",
        r.issues()
    );
}

#[test]
fn map_preserves_fresh_arrays_and_nested_and_empty_lists() {
    let src = r#"
sub many($v: ArrayRef<ArrayRef<Num>>) { }
my $count: Int = map { [] } 1,2;
many([map { [1] } 1,2]);
many([map { [] } 1,2]);
sub ids($v: ArrayRef<Int>) { }
ids([map { map { $_ ? [] : 2 } $_ } 1,2]);
ids([map { $_ ? () : (1,2) } 1,2]);
my @ids: Array<Int> = (1,2);
push @ids, map { (1,'bad') } 1,2;
"#;
    let r = analyze(src);
    let sites = r
        .issues()
        .iter()
        .map(|d| (d.code, &src[d.span.clone()]))
        .collect::<Vec<_>>();
    assert_eq!(
        sites,
        [("TypeMismatch", "[]"), ("TypeMismatch", "'bad'")],
        "{:?}",
        r.issues()
    );
}

#[test]
fn text_fields_shift_when_earlier_integers_are_truncated() {
    let r = analyze(
        r#"
my $data=shift // die;
my ($first,$second,$third)=unpack("N2a4", $data);
my $either=unpack("Na*", $data);
my ($a,$b,$c)=unpack("NCa4", "X");
my ($hex,$next)=unpack("H3C", "123");
my ($short,$gone)=unpack("Z4C","1234");
if (length $data >= 8) {
    my ($n,$tag,$tail)=unpack("Na4C",$data);
    $data="x";
    my $after=unpack("Na4C",$data);
}
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$first", "Int | Str"),
            ("$second", "Int | Str | Undef"),
            ("$third", "Str | Undef"),
            ("$either", "Int | Str"),
            ("$a", "Int"),
            ("$b", "Str"),
            ("$c", "Undef"),
            ("$hex", "Str"),
            ("$next", "Int"),
            ("$short", "Str"),
            ("$gone", "Undef"),
            ("$n", "Int"),
            ("$tag", "Str"),
            ("$tail", "Int | Undef"),
            ("$after", "Int | Str"),
        ],
    );
    let unsupported = analyze(r#"my $x=unpack("C257a2", ""); my $y=unpack("a4C*", "");"#);
    assert_eq!(
        unsupported
            .issues()
            .iter()
            .filter(|d| d.code == "Unchecked")
            .count(),
        2
    );
}

#[test]
fn mixed_unpack_matches_perl_across_truncation_boundaries() {
    // Distinguish native numbers from strings even for numeric-looking hex.
    let formats = [
        "Na4",
        "Na4N",
        "N2Ca2",
        "A2nC",
        "vZ3C",
        "H3C",
        "a0V",
        "Na*",
        "H2a2n",
        "a8 Na4 N2 C5",
    ];
    let out=Command::new("perl").args(["-MB", "-e", r#"
        sub kind { !defined $_[0] ? 'Undef' : B::svref_2object(\$_[0])->FLAGS & B::SVp_IOK() ? 'Int' : 'Str' }
        for my $fmt (@ARGV) {
            for my $n (0..33) {
                my $v = "X" x $n;
                my @items = unpack($fmt, $v);
                my $scalar = unpack($fmt, $v);
                print join(" ", kind($scalar), map { kind($_) } @items), "\n";
            }
        }
    "#]).args(formats).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let want = String::from_utf8(out.stdout).unwrap();
    let mut cases = want.lines();
    for fmt in formats {
        for n in 0..=33 {
            let literal = "X".repeat(n);
            let expected: Vec<_> = cases.next().unwrap().split_whitespace().collect();
            let names: Vec<_> = (1..=expected.len()).map(|i| format!("$v{i}")).collect();
            let args = names.join(",");
            let r = analyze(&format!(
                "my $head=unpack('{fmt}','{literal}'); my ({args})=unpack('{fmt}','{literal}');"
            ));
            assert!(r.issues().is_empty(), "{fmt}/{n}: {:?}", r.issues());
            let actual: Vec<_> = r
                .symbols()
                .iter()
                .filter(|s| s.declaration)
                .map(|s| s.notation())
                .collect();
            let mut padded = expected;
            padded.push("Undef");
            assert_eq!(actual, padded, "{fmt} with {n} bytes");
        }
    }
}

#[test]
fn bare_ref_partitions_known_alternatives_without_guessing_reference_kind() {
    let r = analyze(
        r#"
my $result = shift ? +{ n => 8 } : 'short';
if (ref $result) { my $v=$result->{n} } else { my $error=$result }
my $joined=$result;
die unless ref $result;
my $n=$result->{n};
my $mixed = shift ? [1] : $result;
if (ref $mixed) { my $still=$mixed; }
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$v", "Int"),
            ("$error", "Str"),
            ("$joined", "+{ n: Int } | Str"),
            ("$n", "Int"),
        ],
    );
    let mixed = r
        .symbols()
        .iter()
        .find(|s| s.name == "$still" && s.declaration)
        .unwrap()
        .notation();
    assert!(
        mixed.contains("ArrayRef") && mixed.contains("n: Int"),
        "{mixed}"
    );
}

#[test]
fn ref_or_a_second_test_only_excludes_text_on_the_fallthrough() {
    let r = analyze(
        r#"
sub normalize($body: Str | ArrayRef<Str>, $other: Bool) {
    if (!ref $body or $other) { my $either = $body; return [$body] }
    else { my $array = $body; return $body }
}
"#,
    );
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    types(
        &r,
        &[
            ("$either", "ArrayRef<Str> | Str"),
            ("$array", "ArrayRef<Str>"),
        ],
    );
}
