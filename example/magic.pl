package Example::Magic;
use v5.40;
use Kataron;

package MagicId {
    def __PACKAGE__: Type { value: Int }
    sub unwrap($self): Int { $self->{value} }
}
sub MagicId($v: Int): MagicId { bless +{value => $v}, 'MagicId' }

sub unpack_id<T: Type>($record: +{ id: T }): T { return $record->{id} }
sub choose<T: Type>($flag: Bool, $left: T, $right: T): T {
    $flag ? $left : $right
}
sub positive($n: Int): Bool { $n > 0 }
sub forward($id: MagicId): MagicId { $id }

my $external = choose(positive(41), MagicId(41), MagicId(0));
my $copy = forward(unpack_id(+{ id => $external }));
my $increment = sub ($n: Int): Int { $n + 1 };
say match($copy, MagicId => sub ($id) { $increment->($id->unwrap) });
