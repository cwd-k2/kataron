package Example::Lookup;
use v5.40;
use Kataron;
use Demo::Model qw(count_result lookup_result);
use Demo::Lookup ();

my $row = +{ id => 42, name => 'Lin' };
my $size: Int = Demo::Lookup::count_fields($row);
my $id = Demo::Lookup::get($row, 'id');
my $name = Demo::Lookup::get($row, 'name');
say $size;
say ($id // 0);
say ($name // 'guest');
