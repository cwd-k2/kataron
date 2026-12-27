package Billing::Charge;
use v5.40;
use Kataron ':runtime';
use Exporter 'import';
our @EXPORT_OK = qw(Charge);

def Charge: Type = Int { $_ > 0 };

sub check_keys(@keys: Str): Void {
    # Record types admit extra keys. The public API rejects misspellings.
    for my $key (@keys) {
        die "Unknown parameter: $key\n" unless $key eq 'cents' || $key eq 'units' || $key eq 'credit';
    }
    return;
}

sub calculate($cents: Int, $units: Int, $credit: Int): Charge {
    die "Order too large\n" if $cents > 999999 || $units > 999999 || $credit > 999999;
    my $amount = $cents * $units - $credit;
    die "Credit covers the order\n" unless $amount > 0;
    return $amount;
}
1;
