package Depot::Sales::Freight;
use v5.40;
use Kataron;
use Depot::Model qw(Line Order);
use Depot::Index;

sub base($zone: Str): Int {
    return 420 if $zone eq 'local';
    return 680 if $zone eq 'domestic';
    return 1440 if $zone eq 'island';
    die "unknown delivery zone\n";
}

sub weight[Pure]($line: Line): Int {
    return $line->{grams} * $line->{qty};
}

sub quote($order: Order, $net: Int): Int {
    my $grams = Depot::Index::sum($order->{lines}, \&weight);
    die "parcel exceeds 25 kg\n" if $grams > 25000;
    my $charge = base($order->{zone});
    $charge = 0 if $net >= 10000 && $order->{zone} ne 'island';
    # The first 2 kg are included. Round excess up to whole kilograms.
    if ($grams > 2000) {
        $charge += int(($grams - 2000 + 999) / 1000) * 90;
    }
    return $charge;
}

1;
