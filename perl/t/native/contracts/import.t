use lib 't/lib';
use KataronTest::Native qw(--runtime-only);
use v5.40;
use Test::More;
my @warnings;
BEGIN { $SIG{__WARN__} = sub { push @warnings, @_ } }
use Kataron;
use Kataron;
use Kataron;
BEGIN { $SIG{__WARN__} = 'DEFAULT' }
is_deeply \@warnings, [], 'repeated imports do not redefine the helpers';
sub read_int($n: Int): Int { $n }
eval { read_int('oops') };
like $@, qr/argument 1 expected Int/, 'runtime check is retained';
sub type { 42 }
is type(),42,'ordinary Perl names are available';
done_testing;
