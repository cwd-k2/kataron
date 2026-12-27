use super::{analyze, types};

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
fn source_bindings_take_precedence_over_ambient_names() {
    let report = analyze(
        r#"
my $outer=$ENV{HOME};
{ my %ENV=(HOME=>42); my $inner=$ENV{HOME}; }
{ my @ARGV=(7); my $first=shift @ARGV; }
my $again=$ARGV[0];
"#,
    );
    assert!(report.issues().is_empty(), "{:?}", report.issues());
    types(
        &report,
        &[
            ("$outer", "Str | Undef"),
            ("$inner", "Int"),
            ("$first", "Int"),
            ("$again", "Str | Undef"),
        ],
    );
}
