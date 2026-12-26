package Depot::Supply::Vendor;
use v5.40;
use Kataron;
use Depot::Model qw(State Supplier);
use Depot::Index;

sub onboard($s: State, $id: Str, $days: Int): Str {
    my $supplier: Supplier = +{days => $days, payable => 0, active => 1};
    return Depot::Index::insert($s->{suppliers}, $id, $supplier);
}

sub hold($s: State, $id: Str, $flag: Int): Str {
    my $vendor = Depot::Index::fetch($s->{suppliers}, $id);
    $vendor->{active} = 1 - $flag;
    return "$id hold=$flag";
}

sub active($s: State, $id: Str): Supplier {
    my $vendor = Depot::Index::fetch($s->{suppliers}, $id);
    die "supplier on hold\n" unless $vendor->{active};
    return $vendor;
}

1;
