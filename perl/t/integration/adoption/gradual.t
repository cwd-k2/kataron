use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

# Keep the caller and both surrounding Perl subs unchanged across adoption.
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
    local $checker = "$dir/missing";
    runs($client, "42\n", "$label via ordinary use and Perl prototypes");
}
SKIP: {
    skip 'runtime contracts require the checker', 3 unless -x $checker;
    open my $module, '>', "$dir/Charge.pm" or die $!;
    print {$module} <<'PL';
package Charge;
use Kataron ':runtime';
sub post($amount: Int): Int {
    print "posted\n";
    return $amount;
}
1;
PL
    close $module or die $!;
    my $caller = <<'PL';
use strict;
use warnings;
use Charge;
my $value = shift;
print Charge::post($value), "\n";
PL
    is_deeply invoke($caller, ['42'], ''), [0, "posted\n42\n", ''],
        'ordinary Perl reaches a runtime-checked module';
    my ($exit, $out, $error) = @{invoke($caller, ['invalid'], '')};
    is $out, '', 'a rejected dynamic argument cannot trigger the write';
    ok $exit && $error =~ /argument .*expected Int/, 'the caller sees the argument failure'
        or diag $error;
}
SKIP: {
    skip 'runtime contracts require the checker', 1 unless -x $checker;
    my $client = <<'PL';
use v5.40;
use Billing::Total ();
say Billing::Total::total(+{cents => 250, units => '003', credit => 50});
die "legacy dependency loaded" if grep { exists $INC{$_} }
    qw(Type/Tiny.pm Mouse.pm Moo.pm Function/Return.pm Data/Validator.pm);
PL
    is_deeply run($client, '-I../example/migration/lib'), [0, "700\n", ''],
        'the last migration step runs independently of the original frameworks';
}
done_testing;
