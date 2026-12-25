use Kataron;
use Pricing;

def Delivery: Type = +{ tracking?: Str };

my $item = +{ sku => 'MUG', price => 1800, stock => 8 };
my $qty = 2;
my $quote = Pricing::quote($item, $qty);
my $order = +{ item => $item, quote => $quote };

my $sku = $order->{item}{sku};
my $price = $order->{item}{price};
my $subtotal = $price * $qty;
my $shipping = $order->{quote}{shipping};
my $total = $order->{quote}{total};

my $delivery: Delivery = +{};
my $tracking = $delivery->{tracking};
my $label = $tracking // 'pending';

say "$sku x $qty: $subtotal + $shipping = $total JPY";
say "Tracking: $label";
