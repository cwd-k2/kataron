package Depot::Stock::Quarantine;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Index;
use Depot::Stock::Movement;

sub damage($s: State, $sku: Str, $qty: Int): Str {
    my $item = Depot::Index::fetch($s->{items}, $sku);
    Depot::Stock::Movement::remove($item, $qty);
    $item->{damaged} += $qty;
    return "$sku damaged=$qty";
}

sub inspect($s: State, $sku: Str, $qty: Int, $decision: Str): Str {
    my $item = Depot::Index::fetch($s->{items}, $sku);
    die "not in quarantine\n" if $qty > $item->{damaged};
    if ($decision eq 'release') {
        Depot::Stock::Movement::receive($item, $qty);
    } elsif ($decision ne 'scrap') {
        die "expected release or scrap\n";
    }
    $item->{damaged} -= $qty;
    return "$sku $decision=$qty";
}

1;
