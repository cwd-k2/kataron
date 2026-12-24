use v5.40;
use Kataron;

def Pair<A: Type, B: Type>: Type = +{ first: A, second: B };
data Result<T: Type, E: Type> = Ok(T) | Err(E);

sub swap<A: Type, B: Type>[Pure]($p: Pair<A, B>): Pair<B, A> {
    +{ first => $p->{second}, second => $p->{first} }
}

sub or_else<T: Type, E: Type>[Pure]($result: Result<T, E>, $fallback: T): T {
    my $default: T = $fallback;
    match($result,
        Ok  => sub ($x) { $x },
        Err => sub ($error) { $default },
    )
}

my $p: Pair<Int, Str> = +{ first => 42, second => 'answer' };
my $q: Pair<Str, Int> = swap($p);
my $r: Result<Int, Str> = Ok($q->{second});
say or_else($r, 0);
say or_else(Err('missing'), 0);
