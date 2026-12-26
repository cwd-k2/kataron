package Depot::Audit::Sales;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Index;
use Depot::Sales::Pricing;

sub verify($s: State): Int {
    my $notes: HashRef<Int> = +{};
    for my $credit (values %{$s->{credits}}) {
        my $id = $credit->{order};
        my $order = Depot::Index::fetch($s->{orders}, $id);
        my $line = Depot::Index::fetch($order->{lines}, $credit->{sku});
        die "credit price mismatch\n" if $credit->{amount} != $credit->{qty} * $line->{price};
        $notes->{$id} = ($notes->{$id} // 0) + $credit->{amount};
    }
    my $checked = 0;
    for my $id (keys %{$s->{orders}}) {
        my $order = Depot::Index::fetch($s->{orders}, $id);
        my $stage = $order->{status};
        my $credit = $notes->{$id} // 0;
        if ($stage eq 'cancelled' || $stage eq 'refused') {
            $credit = $order->{billed};
        }
        die "credit mismatch: $id\n" if $order->{credited} != $credit;
        my $net = Depot::Sales::Pricing::subtotal($order);
        if ($stage ne 'draft' && $stage ne 'cancelled') {
            die "invoice mismatch: $id\n" if $order->{billed} != $net + $order->{shipping};
        }
        die "refund mismatch: $id\n" if $order->{refunded} > $order->{paid};
        ++$checked;
    }
    return $checked;
}

1;
