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
