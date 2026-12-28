package Example::Policy;
use v5.40;
use Kataron;
use Demo::Policy qw(Ids);

sub preserve<T: Type>($items: T): T where Archivable<T> { $items }
my $ids: Ids = preserve([21, 42]);
say join(',', @$ids);
