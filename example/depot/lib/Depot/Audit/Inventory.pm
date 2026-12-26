package Depot::Audit::Inventory;
use v5.40;
use Kataron;
use Depot::Model qw(State Purchase);
use Depot::Index;
use Depot::Supply::Purchase;

sub verify($s: State): Int {
    my $reserved: HashRef<Int> = +{};
    my $expected: HashRef<Int> = +{};
    for my $order (values %{$s->{orders}}) {
        my $stage = $order->{status};
        next unless $stage eq 'draft' || $stage eq 'confirmed' || $stage eq 'packed';
        for my $line (values %{$order->{lines}}) {
            my $sku = $line->{sku};
            $reserved->{$sku} = ($reserved->{$sku} // 0) + $line->{qty};
        }
    }
    for my $po (values %{$s->{purchases}}) {
        my $sku = $po->{sku};
        my $due = Depot::Supply::Purchase::outstanding($po);
        $expected->{$sku} = ($expected->{$sku} // 0) + $due;
    }
    my $checked = 0;
    for my $sku (keys %{$s->{items}}) {
        my $item = Depot::Index::fetch($s->{items}, $sku);
        die "incorrect reservations: $sku\n" if $item->{held} != ($reserved->{$sku} // 0);
        die "incorrect inbound: $sku\n" if $item->{inbound} != ($expected->{$sku} // 0);
        die "oversold: $sku\n" if $item->{held} > $item->{units} || $item->{held} < 0;
        die "negative quarantine: $sku\n" if $item->{damaged} < 0;
        ++$checked;
    }
    return $checked;
}

1;
