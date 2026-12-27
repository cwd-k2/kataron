package Depot::Stock::Allocation;
use v5.40;
use Kataron;
use Depot::Model qw(Item);
use Depot::Stock::Planning;

# A blocked line has no spend. An offered line can still leave a shortage.
package Depot::Stock::Offer {
    def __PACKAGE__: Type { units: Int, cost: Int, remaining: Int }
    sub cost[Pure]($self): Int { $self->{cost} }
    sub units[Pure]($self): Int { $self->{units} }
    sub remaining[Pure]($self): Int { $self->{remaining} }
}
package Depot::Stock::Deferred {
    def __PACKAGE__: Type { waiting: Int }
    sub waiting[Pure]($self): Int { $self->{waiting} }
}
def Decision: Type = Depot::Stock::Offer | Depot::Stock::Deferred;

# Prices are positive integer yen. Cap the quantity before multiplication.
sub allocate[Pure]($item: Item, $available: Int): Decision {
    my $need = Depot::Stock::Planning::shortage($item);
    if ($need == 0 || $available < $item->{cost}) {
        return bless +{ waiting => $need }, 'Depot::Stock::Deferred';
    }
    my $limit = int($available / $item->{cost});
    my $buy = $limit < $need ? $limit : $need;
    return bless +{
        units => $buy, cost => $buy * $item->{cost}, remaining => $need - $buy
    }, 'Depot::Stock::Offer';
}

def Line: Type = +{ buy: Int, spend: Int, pending: Int };

sub line[Pure]($item: Item, $available: Int): Line {
    my $decision = allocate($item, $available);
    return match($decision,
        'Depot::Stock::Offer' => sub ($offer) {
            +{ buy => $offer->units, spend => $offer->cost, pending => $offer->remaining }
        },
        'Depot::Stock::Deferred' => sub ($wait) {
            +{ buy => 0, spend => 0, pending => $wait->waiting }
        },
    );
}

1;
