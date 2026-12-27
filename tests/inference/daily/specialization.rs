use super::{analyze, types};
use std::process::Command;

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
sub pack_item { return +{sku => $_[0], count => $_[1]} }
sub duplicate { [$_[1], $_[1]] }
sub other { return +{sku => $_->[0]} }
sub dynamic { return +{sku => $_[$i]} }
sub huge { return +{sku => $_[999999999]} }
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
fn partial_signature_preserves_demands_and_specializes_each_call() {
    let r = analyze(
        r#"
package TextReader;
sub row($self, $id: Int): Str { 'ok' }
package NumberReader;
sub row($self, $id: Str): Int { 1 }
package main;
sub fetch($source, $id: Int) { $source->row($id) }
my $reader = bless +{}, 'TextReader';
my $other = bless +{}, 'NumberReader';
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
