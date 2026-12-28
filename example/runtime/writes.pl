package Example::Writes;
use v5.40;
use Kataron qw(:check :runtime);

sub next_id[Pure]($id: Int): Int { $id + 1 }
my $id: Int = 40;
$id = next_id($id);
my $record: +{ id: Int } = +{ id => $id };
$record->{id} = next_id($id);
say $record->{id};
