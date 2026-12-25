use v5.40;
use Test::More;
use File::Temp qw(tempdir);
use File::Spec;
use IPC::Open3;
use Symbol qw(gensym);
use Config;
use Kataron ();

my $dir = tempdir(CLEANUP => 1);
my $file = "$dir/script.pl";
my $magic = defined &Kataron::Magic::native;
our $checker = $ENV{KATARON_BIN} // File::Spec->rel2abs('../target/debug/kataron');

sub run ($src, @args) {
    return invoke($src, ["arg"], "stdin\n", @args);
}
sub invoke ($src, $argv, $input, @args) {
    open my $fh, '>:raw', $file or die $!;
    print {$fh} $src;
    close $fh or die $!;
    local $ENV{PERL5LIB} = join $Config{path_sep}, 'blib/lib', 'blib/arch', $dir;
    local $ENV{PATH} = '';
    local $ENV{KATARON_BIN} = $checker;
    my $err = gensym;
    my $pid = open3(my $in, my $out, $err, $^X, @args, $file, @$argv);
    print {$in} $input;
    close $in;
    local $/;
    my $stdout = <$out>;
    my $stderr = <$err>;
    waitpid($pid,0);
    return [$?, $stdout, $stderr];
}
sub runs ($src,$expected,$label) {
    is_deeply run($src), [0,$expected,''], $label;
}

{
    # No PATH search, subprocess, static checker, or Magic contracts by default.
    local $checker = "$dir/missing";
    runs(<<'PL', "before\nafter\ncheck\nwrong\narg\nstdin\ndata\n", 'original Perl process and phases');
BEGIN { print "before\n" }
use Kataron; sub id($x: Int): Int { $x }
BEGIN { say 'after' }
CHECK { say 'check' }
die if exists $INC{'Kataron/Checked.pm'} || exists $INC{'Kataron/Runtime.pm'};
die if $0 ne __FILE__ || __LINE__ != 6;
my $bad: Int = id('wrong');
say $bad;
say $ARGV[0];
print scalar <STDIN>;
print <DATA>;
__DATA__
data
PL
}
runs(<<'PL', "42\nwrong\n", 'nested annotations, forward declaration and callback');
use Kataron;
use Kataron;
where<T: Type> (IsSubtype<T, Num>) {
  sub twice($n: T): Num { $n + $n }
}
sub apply<T: Type, E: Effect>[E]($x: T, $f: [E](T) -> T): T;
sub apply<
    T: Type, E: Effect
>[E]($x: T, $f: [E](T) -> T): T
    where Printable<T> { $f->($x) }
my $row
    : +{ a: ArrayRef<ArrayRef<Int>>, ..R } = +{a=>[[21]]};
say apply($row->{a}[0][0], sub ($x: Int): Int {twice($x)});
my ($a: Str, $b: Int) = ('unused', 'wrong');
say $b;
PL
runs(<<'PL', "42\n1\n1\n", 'value declarations, alternatives and executable predicates');
use Kataron;
data Option<T: Type> = Some(T) | None;
def Positive($n: Int): Prop = $n > 0;
def Even: Int -> Prop = def ($n: Int) { $n % 2 == 0 };
def printer: Printable<Int> = +{ show => sub ($v: Int): Str { "$v" } };
my $n = match(Some(42), Some => sub ($x) { $x }, None => sub { 0 });
say printer->{show}->($n);
say decide(Positive($n));
say decide(Even($n));
PL
runs(<<'PL', "sub f(\$x: Int): Int\nmy \$x: Str = 'hi';\n42\n", 'Perl owns quotes, POD, heredocs, eval and scope');
use Kataron;
say q{sub f($x: Int): Int};
print <<'TEXT';
my $x: Str = 'hi';
TEXT
=head1 sub ignored($n: Int): Int

=cut

eval q{ my $x: Int = 42; say $x }; die $@ if $@;
no Kataron;
die if eval q{my $n: Int = 2; 1};
PL
open my $mod, '>', "$dir/Types.pm" or die $!;
print {$mod} <<'PL';
package Types;
use Kataron;
use Exporter 'import';
our @EXPORT_OK = qw(Id identity);
def Id: Type = Int;
sub identity($v: Id): Id { $v }
1;
PL
close $mod;
my $client = "use Kataron;\nuse Types qw(Id identity);\nmy \$i: Id = identity(42);\nsay \$i;\n";
runs($client, "42\n", 'Perl loads the provider normally');
like run("use Kataron ':unknown';\n")->[2], qr/unknown flag/, 'unknown flags fail';
runs("use Kataron; sub check { validate<Int>(1) } say 'ok';\n", "ok\n", 'unused typed operations need no metadata');
for my $op ('validate<Int>(1)', 'resolve<Show<Int>>()') {
    like run("use Kataron; $op;\n")->[2], qr/requires resolved types/, 'type-directed operations fail explicitly';
}
SKIP: {
    skip 'optional compiler tests require cargo build', 4 unless -x $checker;
    runs($client =~ s/use Kataron;/use Kataron ':check';/r, "42\n", 'checked provider');
    my $bad = run("use Kataron ':check';\nmy \$n: Int='oops';\nsay 'never';\n", '-c');
    ok $bad->[0] && !$bad->[1], 'static failure during perl -c';
    like $bad->[2], qr/\Q$file\E:2 .*TypeMismatch/, 'checker reports the real file and line';
    runs("use Kataron ':check';\nsay __LINE__;\nprint <DATA>;\n__DATA__\nend\n","2\nend\n",'check preserves source identity and DATA');
}
SKIP: {
    skip 'requires checker', 3 unless -x $checker;
    runs(<<'PL', "42\n", 'dictionary resolution uses the checker with runtime contracts');
use Kataron ':runtime';
def Show<T: Type>: Type = +{run: (T) -> Str};
impl Show<Int> = +{run => sub ($x:Int): Str { "$x" }};
my $dict = resolve<Show<Int>>();
say $dict->{run}->(42);
PL
    like run("use Kataron ':runtime';\nsub width(\$x: Str): Int { length \$x }\nwidth([]);\n")->[2],
        qr/argument .*expected Str/, 'runtime-only failure at the call';
    runs(<<'PL', "bad\nok\n", 'validation inspects the value and preserves both alternatives');
use Kataron ':runtime';
data Result<T: Type,E: Type> = Ok(T) | Err(E);
def Positive: Type = Int { $_ > 0 };
for my $x (-1,42) {
    say match(validate<Positive>($x), Ok => sub ($v) { 'ok' }, Err => sub ($e) { 'bad' });
}
PL
}
SKIP: {
    skip 'requires native extension and checker', 1 unless $magic && -x $checker;
    runs(<<'PL', "rust\n4\n", 'CHECK installs verified witnesses');
use Kataron qw(:check :runtime);
sub width($x: Str): Int {length $x}
say Kataron::Magic::elision(\&width);
say width('test');
PL
}
SKIP: {
    skip 'requires checker', 6 unless -x $checker;
    runs(<<'PL', "1\n1\nbad\nbad\nbad\n", 'recursive contracts inspect every payload, allow sharing and reject cycles');
use Kataron ':runtime';
data Tree<T: Type> = Leaf(T) | Branch(TupleRef<Tree<T>, Tree<T>>);
data Box<T: Type> = Box(T);
sub accepts($tree: Tree<Int>): Int { 1 }
sub unbox($thing: Box<Box<Int>>): Int { 1 }
my $leaf = Leaf(42);
my $shared = Branch([$leaf,$leaf]);
say accepts(Branch([$shared,$shared]));
say unbox(Box(Box(1)));
for my $check (sub { accepts(Branch([Leaf('oops'), Leaf('oops')])) },
               sub { unbox(Box(Box('oops'))) },
               sub { $shared->[1][1] = $shared; accepts($shared) }) {
    eval { $check->() };
    say $@ =~ /expected variant/ ? 'bad' : 'missed';
}
PL
    runs(<<'PL', "2:3\nanswer\nrejected\n", 'generic categories distinguish numeric strings and preserve dual values');
use Scalar::Util qw(dualvar);
use Kataron ':runtime';
sub join_strings<T: Type>($a: T, $b: T): T { "$a:$b" }
sub first<T: Type>($a: T, $b: T): T { $a }
say join_strings('2','3');
say first(dualvar(42,'answer'),42);
eval { first(42,'oops') };
say $@ =~ /expected var/ ? 'rejected' : 'missed';
PL
    runs(<<'PL', "1\n1\nbad\n", 'recursive type arguments can alternate between two specializations');
use Kataron ':runtime';
data Alternating<A: Type,B: Type> = Last(A) | Next(Alternating<B,A>);
sub start($x: Alternating<Int,Str>): Int { 1 }
say start(Next(Last('x')));
say start(Next(Next(Last(42))));
eval { start(Next(Next(Last('bad')))) };
say $@ =~ /expected variant/ ? 'bad' : 'missed';
PL
    runs(<<'PL', "ok\nbad\n", 'long recursive chains terminate and still check the final payload');
use Kataron ':runtime';
data Chain<T: Type> = Final(T) | Link(Chain<T>);
sub inspect_chain($x: Chain<Int>): Int { 1 }
for my $end (42, 'oops') {
    my $item = Final($end);
    for (1..128) { $item = Link($item) }
    eval { inspect_chain($item) };
    say $@ =~ /expected variant/ ? 'bad' : 'ok';
}
PL
    for my $flags (":runtime",":check :runtime") {
        open my $sample, '<', '../example/fold.pl' or die $!;
        my $src = do {local $/; <$sample>};
        runs($src =~ s/use Kataron;/use Kataron qw($flags);/r, "42\n12\n2:3:7\n", "recursive fold $flags");
    }
}
{
    open my $sample, '<', '../tests/fixtures/daily/cost.pl' or die $!;
    local $checker = 'must-not-run';
    runs(do {local $/; <$sample>}, "700\n", 'typed daily script runs without a checker');
}
{
    local $checker = 'must-not-run';
    for my $case (
        [lines => ['../tests/fixtures/daily/in.tsv'], '', "2\n"],
        [sum => [], "a\t2\nb\tbogus\nbad\nc\t3\n", "5\n"],
        [count => [], '', "blue 1\nred 2\n"],
        [squares => [], '', "4,16\n"],
        [date => ['2025-08-14'], '', "2026-08-14\n"],
        [port => [], '', "8081\n"],
        [port => ['1234'], '', "1235\n"],
        [options => [], '', "11\n"],
        [options => ['--limit','21'], '', "22\n"],
        [config => [], '', "5\n"],
        [path => [], '', File::Spec->catfile('data','log.txt') . "\n"],
    ) {
        my ($name, $argv, $input, $output) = @$case;
        open my $sample, '<', "../example/daily/$name.pl" or die $!;
        my $src = do {local $/; <$sample>};
        is_deeply invoke($src, $argv, $input), [0,$output,''], "typed $name with @$argv";
    }
}
{
    require JSON::PP;
    local $checker = 'must-not-run';
    open my $sample, '<', '../example/checkout/quote.pl' or die $!;
    my $src = do { local $/; <$sample> };
    for my $case (
        ['sku=MUG&qty=2', 200, {subtotal=>3600, shipping=>600, total=>4200}],
        ['sku=MUG&qty=3', 200, {subtotal=>5400, shipping=>0, total=>5400}],
        ['sku=MUG&qty=8', 200, {subtotal=>14400, shipping=>0, total=>14400}],
        ['sku=MUG&qty=9', 409, {error=>'insufficient_stock'}],
        ['sku=CUP&qty=1', 404, {error=>'unknown_sku'}],
        ['sku=MUG&qty=0', 400, {error=>'invalid_query'}],
        ['sku=MUG&qty=2&price=0', 400, {error=>'invalid_query'}],
    ) {
        my ($query,$code,$body) = @$case;
        local $ENV{QUERY_STRING} = $query;
        my ($exit,$response,$err) = @{invoke($src, [], '', '-I../example/checkout/lib')};
        is_deeply [$exit,$err], [0,''], "checkout $query";
        my ($headers,$json) = split /\r\n\r\n/, $response, 2;
        like $headers, qr/^Status: $code [^\r\n]+\r\nContent-Type: application\/json\z/, "status $code";
        is_deeply JSON::PP::decode_json($json), $body, "response $query";
    }
}
{
    local $checker = 'must-not-run';
    open my $sample, '<', '../example/checkout/receipt.pl' or die $!;
    my $src = do { local $/; <$sample> };
    is_deeply invoke($src, [], '', '-I../example/checkout/lib'),
        [0,"MUG x 2: 3600 + 600 = 4200 JPY\nTracking: pending\n",''],
        'receipt uses the quote and falls back when tracking is absent';
}
{
    open my $pm, '>', "$dir/External.pm" or die $!;
    print {$pm} "package External; sub price { 73 } 1;\n";
    close $pm;
    mkdir "$dir/stubs" or die $!;
    open my $pt, '>', "$dir/stubs/External.pt" or die $!;
    print {$pt} 'package External; sub price($sku: Int): Int;';
    close $pt;

    my $script = "use Kataron;\nuse External ();\nsay External::price('tea');\n";
    runs($script, "73\n", 'plain Perl never loads a .pt or runs its checks');
    SKIP: {
        skip 'requires checker', 2 unless -x $checker;
        $script =~ s/use Kataron;/use Kataron ':check';/;
        like run($script, "-I$dir/stubs", '-c')->[2], qr/TypeMismatch/, 'opt-in checking reads a .pt from the include path';
        is_deeply run($script =~ s/'tea'/12/r, "-I$dir/stubs"), [0,"73\n",''], 'only the .pm supplies executable code';
    }
}
SKIP: {
    skip 'requires checker', 4 unless -x $checker;
    open my $pt, '>', "$dir/script.pt" or die $!;
    print {$pt} 'package main; sub ident($n: Int): Int;';
    close $pt;
    my $body = "sub ident { my (\$n) = \@_; return \$n }\nsay ident('tea');\n";
    runs("use Kataron;\n$body", "tea\n", 'ordinary execution ignores a sibling interface');
    runs("use Kataron ':runtime';\n$body", "tea\n", 'runtime alone does not install static sibling contracts');
    like run("use Kataron ':check';\n$body", '-c')->[2], qr/TypeMismatch/, 'check reads a sibling even without a use statement';
    $body =~ s/'tea'/12/;
    runs("use Kataron ':check';\n$body", "12\n", 'matching input satisfies sibling declaration');
}
done_testing;
