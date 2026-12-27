use lib 't/lib';
use KataronTest::Compiler;
use v5.40;
use Test::More;
use Kataron ':runtime';
def Row: Type = +{ id: Int, label?: Str | Undef };
def Rows: Type = ArrayRef<Row>;
sub rows($xs: Rows): Rows { $xs }
sub scores($table: HashRef<ArrayRef<Int>>): Int { 1 }
sub apply<a: Type, b: Type>($x: a, $f: (a) -> b): b { $f->($x) }
is_deeply rows([+{id=>2}, +{id=>1, label=>undef}]), [+{id=>2}, +{id=>1, label=>undef}];
is scores(+{a=>[1,2]}), 1;
is apply(2, sub ($n) { $n + 1 }), 3;
for my $bad (sub { rows([+{}]) }, sub { scores(+{a=>['bad']}) }, sub { apply(1, 'bad') }) {
    eval { $bad->() };
    like $@, qr/argument .*expected/;
}
my $x: Str | Int | Undef = undef;
$x = 'ok';
eval { $x = [] };
like $@, qr/assignment/;
is $x, 'ok';
def Meta: Type = +{ client.version: Str };
sub version($row: Meta): Str { $row->{'client.version'} }
is version(+{'client.version' => 'v1'}), 'v1', 'literal dotted field';
eval { version(+{client => +{version => 'v1'}}) };
like $@, qr/argument .*expected/, 'dotted field is not nested';
sub echo_handle($fh: IO::Handle): IO::Handle { $fh }
open my $fh, '<', __FILE__ or die $!;
is echo_handle($fh), $fh, 'lexical handle at both boundaries';
eval { echo_handle(+{}) };
like $@, qr/argument .*expected/, 'a hash is not a handle';
sub echo_dir($dh: DirHandle): DirHandle { $dh }
opendir my $dh, '.' or die $!;
my $position = telldir $dh;
is echo_dir($dh), $dh, 'directory handle at both boundaries';
is telldir($dh), $position, 'validation preserves the directory position';
eval { echo_dir($fh) };
like $@, qr/argument .*expected/, 'a stream is not a directory';
closedir $dh;
eval { echo_dir($dh) };
like $@, qr/argument .*expected/, 'a closed directory is rejected';
close $fh;
done_testing;
