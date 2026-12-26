package Depot::Model;
use v5.40;
use Kataron;
use Exporter 'import';

our @EXPORT_OK = qw(State Item Customer Supplier Purchase Line Order Parcel Credit);

# Monetary quantities are integer yen. Held stock is included in on-hand units.
def Item: Type = +{
    price: Int, cost: Int, grams: Int, reorder: Int, active: Int,
    units: Int, held: Int, inbound: Int, damaged: Int
};
def Customer: Type = +{
    zone: Str, discount: Int, limit: Int, balance: Int, blocked: Int
};
def Supplier: Type = +{ days: Int, payable: Int, active: Int };
def Purchase: Type = +{
    supplier: Str, sku: Str, ordered: Int, received: Int, cost: Int,
    paid: Int, status: Str
};
def Line: Type = +{
    sku: Str, qty: Int, returned: Int, price: Int, cost: Int, grams: Int
};
def Order: Type = +{
    customer: Str, status: Str, lines: HashRef<Line>, zone: Str,
    shipping: Int, billed: Int, paid: Int, credited: Int, refunded: Int
};
def Parcel: Type = +{
    order: Str, carrier: Str, tracking: Str, status: Str, attempts: Int
};
def Credit: Type = +{
    order: Str, sku: Str, qty: Int, amount: Int, condition: Str
};
def State: Type = +{
    items: HashRef<Item>, customers: HashRef<Customer>,
    suppliers: HashRef<Supplier>, purchases: HashRef<Purchase>,
    orders: HashRef<Order>, parcels: HashRef<Parcel>, credits: HashRef<Credit>
};

sub empty[Pure](): State {
    return +{
        items => +{}, customers => +{}, orders => +{},
        suppliers => +{}, purchases => +{}, parcels => +{}, credits => +{}
    };
}

1;
