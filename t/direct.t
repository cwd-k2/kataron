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
our $checker = $ENV{KATARON_CHECK_BIN} // File::Spec->rel2abs('target/debug/kataron-check');

sub run ($src, @args) {
    open my $fh, '>:raw', $file or die $!;
    print {$fh} $src;
    close $fh or die $!;
    local $ENV{PERL5LIB} = join $Config{path_sep}, 'blib/lib', 'blib/arch', $dir;
    local $ENV{PATH} = '';
    local $ENV{KATARON_CHECK_BIN} = $checker;
    my $err = gensym;
    my $pid = open3(my $in, my $out, $err, $^X, @args, $file, 'arg');
    print {$in} "stdin\n";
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
done_testing;
