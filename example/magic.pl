use v5.40;
use Kataron -runtime;

newtype UserId = Int;
sub unpack_id :T({id: a} -> a) ($record) { return $record->{id} }
sub forward :T(UserId -> UserId) ($id) { $id }

my $external = UserId(41);
my $copy = forward(unpack_id({id => $external}));
my $increment = sub :T(Int -> Int) ($n) { $n + 1 };
say $increment->(UserId::unwrap($copy));
