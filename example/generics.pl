use v5.40;
use Kataron;

def Pair<A: Type, B: Type>: Type = +{ first: A, second: B };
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

sub swap<A: Type, B: Type>($p: Pair<A, B>): Pair<B, A> {
    +{ first => $p->{second}, second => $p->{first} }
}

sub or_else<T: Type, E: Type>($result: Result<T, E>, $fallback: T): T {
    my $default: T = $fallback;
    match($result,
        Ok  => sub ($x) { $x->value },
        Err => sub ($error) { $default },
    )
}

my $p: Pair<Int, Str> = +{ first => 42, second => 'answer' };
my $q: Pair<Str, Int> = swap($p);
my $r: Result<Int, Str> = Ok($q->{second});
say or_else($r, 0);
say or_else(Err('missing'), 0);
