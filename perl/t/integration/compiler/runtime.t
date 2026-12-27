use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

SKIP: {
    skip 'requires checker', 4 unless -x $checker;
    runs(<<'PL', "hello\n", 'typed native fields and inherited method keep the receiver class');
use v5.40;
use feature 'class';
no warnings 'experimental::class';
use Kataron ':runtime';
class Person {
    field $id: Int :param :reader;
    field $name: Str :param :reader;
    method info($n: Int): Str { $name }
    method copy(): __CLASS__ { __CLASS__->new(id => $id, name => $name) }
}
class Child :isa(Person) {}
my $c = Child->new(id => 1, name => 'hello');
my $copy = $c->copy;
die unless $copy isa Child;
say $copy->info(2);
PL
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
package Ok {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Ok<T: Type>($v: T): Ok<T> { bless +{value => $v}, 'Ok' }
package Err {
    def __PACKAGE__<E: Type>: Type { value: E }
    sub value($self): E { $self->{value} }
}
sub Err<E: Type>($v: E): Err<E> { bless +{value => $v}, 'Err' }
def Result<T: Type, E: Type>: Type = Ok<T> | Err<E>;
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
