package Depot::Sales::Account;
use v5.40;
use Kataron;
use Depot::Model qw(State Customer);
use Depot::Index;
use Depot::Sales::Freight;

sub register($s: State, $id: Str, $zone: Str, $discount: Int, $limit: Int): Str {
    Depot::Sales::Freight::base($zone);
    die "discount exceeds 30 percent\n" if $discount > 30;
    my $customer: Customer = +{
        zone => $zone, discount => $discount, limit => $limit,
        balance => 0, blocked => 0
    };
    return Depot::Index::insert($s->{customers}, $id, $customer);
}

sub terms($s: State, $id: Str, $limit: Int, $discount: Int): Str {
    my $customer = Depot::Index::fetch($s->{customers}, $id);
    die "discount exceeds 30 percent\n" if $discount > 30;
    die "outstanding balance exceeds limit\n" if $customer->{balance} > $limit;
    $customer->{limit} = $limit;
    $customer->{discount} = $discount;
    return "$id limit=$limit discount=$discount";
}

sub block($s: State, $id: Str, $flag: Int): Str {
    my $customer = Depot::Index::fetch($s->{customers}, $id);
    $customer->{blocked} = $flag;
    return "$id blocked=$flag";
}

sub active($s: State, $id: Str): Customer {
    my $customer = Depot::Index::fetch($s->{customers}, $id);
    die "account on hold\n" if $customer->{blocked};
    return $customer;
}

1;
