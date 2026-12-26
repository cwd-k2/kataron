use v5.40;
use LineItem;

my $line = LineItem->new(sku => 'MUG', quantity => '003');
my $sku = $line->sku;
my $quantity = $line->quantity;
my $discount = $line->discount;
my $note = $line->note;
my $tags = $line->tags;
my $tag = $tags->[0];
my $updated = $line->quantity('005');
say "$sku $quantity $discount $tag $updated";
