package Depot::Finance::Balance;
use v5.40;
use Kataron;
use Depot::Model qw(Order Purchase State);
use Depot::Finance::Payable;
use Depot::Index;
use Depot::Sales::Pricing;

sub net_sales[Pure]($order: Order): Int {
    return $order->{billed} - $order->{credited};
}

sub gross_margin[Pure]($order: Order): Int {
    return 0 if $order->{status} eq 'draft' || $order->{status} eq 'cancelled';
    return Depot::Index::sum($order->{lines}, \&Depot::Sales::Pricing::contribution);
}

sub cash_in[Pure]($order: Order): Int {
    return $order->{paid} - $order->{refunded};
}

sub cash_out[Pure]($po: Purchase): Int {
    return $po->{paid};
}

sub statement[Pure]($s: State): Str {
    my $sales = Depot::Index::sum($s->{orders}, \&net_sales);
    my $margin = Depot::Index::sum($s->{orders}, \&gross_margin);
    my $in = Depot::Index::sum($s->{orders}, \&cash_in);
    my $out = Depot::Index::sum($s->{purchases}, \&cash_out);
    my $net = $in - $out;
    my $due = $sales - $in;
    my $payable = Depot::Index::sum($s->{purchases}, \&Depot::Finance::Payable::due);
    return "sales=$sales goods_margin=$margin receivable=$due payable=$payable cash=$net";
}

1;
