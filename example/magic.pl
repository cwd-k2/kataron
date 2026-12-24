package Example::Magic;
use v5.40;
use Kataron;

data UserId = UserId(Int);

sub unpack_id<T: Type>[Pure]($record: +{ id: T }): T { return $record->{id} }
sub choose<T: Type>[Pure]($flag: Bool, $left: T, $right: T): T {
    $flag ? $left : $right
}
sub positive[Pure]($n: Int): Bool { $n > 0 }
sub forward[Pure]($id: UserId): UserId { $id }

my $external = choose(positive(41), UserId(41), UserId(0));
my $copy = forward(unpack_id(+{ id => $external }));
my $increment = sub[Pure]($n: Int): Int { $n + 1 };
say match($copy, UserId => sub ($n) { $increment->($n) });
