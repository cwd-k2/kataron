package Depot::Report::Budget;
use v5.40;
use Kataron;
use Depot::Model qw(State);
use Depot::Index;
use Depot::Stock::Allocation;

# Use a stable SKU order for reproducible previews. If one line is too
# expensive, a cheaper item later in the list can still use the remainder.
sub preview($state: State, $budget: Int): Str {
    my $balance = $budget;
    my $pending = 0;
    my $out = "sku\tbuy\tspend\tpending\n";
    my $items = $state->{items};
    for my $sku (sort keys %$items) {
        my $item = Depot::Index::fetch($items, $sku);
        my $line = Depot::Stock::Allocation::line($item, $balance);
        next if $line->{buy} == 0 && $line->{pending} == 0;
        $balance -= $line->{spend};
        $pending += $line->{pending};
        $out .= "$sku\t$line->{buy}\t$line->{spend}\t$line->{pending}\n";
    }
    my $spent = $budget - $balance;
    return $out . "spent=$spent remaining=$balance pending=$pending\n";
}

1;
