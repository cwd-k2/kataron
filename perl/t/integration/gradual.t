use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

# Keep the caller and both surrounding Perl subs unchanged across adoption.
local $checker = "$dir/missing";
my $client = <<'PL';
use strict;
use warnings;
use Invoice;
sub render ($) { print "$_[0]\n" }
render Invoice::total(2);
PL

my $plain = 'sub total { unit_price() * $_[0] }';
my $typed = <<'PL';
{
    use Kataron;
    sub total($count: Int): Int { unit_price() * $count }
}
PL

my $invoice = <<'PL';
package Invoice;
use strict;
use warnings;
sub unit_price { base_price(20) }
%s
sub base_price ($) { $_[0] + 1 }
1;
PL

for my $step (['original', $plain], ['one typed sub', $typed], ['rollback', $plain]) {
    my ($label, $total) = @$step;
    open my $module, '>', "$dir/Invoice.pm" or die $!;
    printf {$module} $invoice, $total;
    close $module or die $!;
    runs($client, "42\n", "$label via ordinary use and Perl prototypes");
}
done_testing;
