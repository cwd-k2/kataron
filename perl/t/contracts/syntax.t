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
is_deeply rows([{id=>2}, {id=>1, label=>undef}]), [{id=>2}, {id=>1, label=>undef}];
is scores({a=>[1,2]}), 1;
is apply(2, sub ($n) { $n + 1 }), 3;
for my $bad (sub { rows([{}]) }, sub { scores({a=>['bad']}) }, sub { apply(1, 'bad') }) {
    eval { $bad->() };
    like $@, qr/argument .*expected/;
}
my $x: Str | Int | Undef = undef;
$x = 'ok';
eval { $x = [] };
like $@, qr/assignment/;
is $x, 'ok';
done_testing;
