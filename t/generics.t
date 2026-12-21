use v5.40;
use Test::More;
use Kataron -runtime;

type Pair(a, b) = {first: a, second: b};
type Flip(x, y) = Pair(y, x);
data Result(a, e) = Ok(a) | Err(e);
data Option(item) = Some(item) | None;

sub external :T(a -> a);
ok !defined(&external), 'forward declaration does not install a runtime implementation';
sub copy :T(value -> value) ($x) { my $y :T(value) = $x; $y }
is copy(1), 1;
is copy('str'), 'str', 'each invocation gets a fresh environment';
sub bad :T(a -> a) ($x) { my $y :T(a) = 'str'; $y }
eval { bad(2) };
like $@, qr/assignment/, 'local type references the surrounding argument';
sub pair :T(Flip(Int, Str) -> Int) ($pair) { $pair->{second} }
is pair({first=>'a', second=>2}), 2;
eval { pair({first=>2, second=>'oops'}) };
like $@, qr/expected record/;
sub take :T(Result(Int, Str) -> Int) ($r) {
    match($r, Ok => sub ($x) { $x }, Err => sub ($e) { 0 })
}
is take(Ok(42)), 42;
is take(Err('oops')), 0;
eval { take(Ok('oops')) };
like $@, qr/expected data/;
my $nested :T(Option(Result(Int, Str))) = None();
$nested = Some(Ok(1));
eval { $nested = Some(Ok('x')) };
like $@, qr/assignment/;
for my $type ('Pair', 'Pair(Int)', 'Pair(Int, Str, Num)', 'Option()', 'Option(a)') {
    eval { Kataron::Syntax::value(Kataron::Registry::types('main'), $type) };
    ok $@, "reject $type";
}
for my $head ('Bad(a,a)', 'Bad(A)', 'Bad(where)', 'Bad()') {
    eval "type $head = Int;";
    ok $@, "reject $head";
}
eval q{type Invalid(a) = b;};
like $@, qr/unbound type variable b/;
type Dup(a) = {x: a, y: a};
my $huge = ('Dup(' x 16) . 'Int' . (')' x 16);
eval { Kataron::Syntax::value(Kataron::Registry::types('main'), $huge) };
like $@, qr/type expansion limit/;
done_testing;
