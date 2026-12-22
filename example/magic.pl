use v5.40;
use Kataron -runtime;

newtype UserId = Int;
sub unpack_id :T({id: a} -> a) ($record) { return $record->{id} }
sub choose :T(Bool, a, a -> a) ($flag, $left, $right) { $flag ? $left : $right }
sub forward :T(UserId -> UserId) ($id) { $id }

my $external = choose(!!1, UserId(41), UserId(0));
my $copy = forward(unpack_id({id => $external}));
my $increment = sub :T(Int -> Int) ($n) { $n + 1 };
say $increment->(UserId::unwrap($copy));
