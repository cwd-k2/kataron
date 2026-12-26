package Depot::Finance::Payable;
use v5.40;
use Kataron;
use Depot::Model qw(Purchase State);
use Depot::Index;

sub due[Pure]($po: Purchase): Int {
    return $po->{received} * $po->{cost} - $po->{paid};
}

sub remit($s: State, $id: Str, $amount: Int): Str {
    my $po = Depot::Index::fetch($s->{purchases}, $id);
    die "payment exceeds deliveries\n" if $amount > due($po);
    my $supplier = Depot::Index::fetch($s->{suppliers}, $po->{supplier});
    $po->{paid} += $amount;
    $supplier->{payable} -= $amount;
    return "$id remitted=$amount";
}

1;
