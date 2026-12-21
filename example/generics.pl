use v5.40;
use Kataron -runtime;

BEGIN {
    type qw(Pair a b) => '{first: a, second: b}';
    data qw(Result a e) => Ok => 'a', Err => 'e';
}

sub swap :T(Pair(a, b) -> Pair(b, a)) ($p) {
    +{first => $p->{second}, second => $p->{first}}
}

sub or_else :T(Result(a, e), a -> a) ($result, $fallback) {
    my $default :T(a) = $fallback;
    match($result,
        Ok  => sub ($x) { $x },
        Err => sub ($error) { $default },
    )
}

my $p :T(Pair(Int, Str)) = {first => 42, second => 'answer'};
my $q :T(Pair(Str, Int)) = swap($p);
my $r :T(Result(Int, Str)) = Ok($q->{second});
say or_else($r, 0);
say or_else(Err('missing'), 0);
