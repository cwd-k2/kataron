use lib 't/lib';
use KataronTest::Compiler;
use v5.40;
use Test::More;
use Kataron ':runtime';

def Pair<a: Type, b: Type>: Type = +{ first: a, second: b };
def Flip<x: Type, y: Type>: Type = Pair<y, x>;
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
package Some {
    def __PACKAGE__<T: Type>: Type { value: T }
    sub value($self): T { $self->{value} }
}
sub Some<T: Type>($v: T): Some<T> { bless +{value => $v}, 'Some' }
package None {
    def __PACKAGE__: Type;
}
sub None(): None { bless +{}, 'None' }
def Option<T: Type>: Type = Some<T> | None;

sub external<a: Type>($x0: a): a;
ok !defined(&external), 'forward declaration does not install a runtime implementation';
sub copy<value: Type>($x: value): value { my $y: value = $x; $y }
is copy(1), 1;
is copy('str'), 'str', 'each invocation gets a fresh environment';
sub bad<a: Type>($x: a): a { my $y: a = 'str'; $y }
eval { bad(2) };
like $@, qr/assignment/, 'local type references the surrounding argument';
sub pair($pair: Flip<Int, Str>): Int { $pair->{second} }
is pair(+{first=>'a', second=>2}), 2;
eval { pair(+{first=>2, second=>'oops'}) };
like $@, qr/expected record/;
sub take($r: Result<Int, Str>): Int {
    match($r, Ok => sub ($x) { $x->value }, Err => sub ($e) { 0 })
}
is take(Ok(42)), 42;
is take(Err('oops')), 0;
eval { take(Ok('oops')) };
like $@, qr/expected union/;
my $nested: Option<Result<Int, Str>> = None();
$nested = Some(Ok(1));
eval { $nested = Some(Ok('x')) };
like $@, qr/assignment/;
eval { my $wrong: Option<Result<Int, Str>> = Some(Err([])) };
like $@, qr/assignment/, 'nested variant payloads are checked';
done_testing;
