package LineItem;
use v5.40;
use Moo;
use Types::Standard qw(Int Str Maybe ArrayRef);
use Local::Quantity qw(quantity_input);

has sku => (is => 'ro', isa => Str, required => 1);
has quantity => (is => 'rw', isa => Int, coerce => quantity_input(), required => 1);
has discount => (is => 'ro', isa => Int, default => sub { 0 });
has note => (is => 'rw', isa => Maybe[Str]);
has tags => (is => 'ro', isa => ArrayRef[Str], lazy => 1, builder => '_build_tags');

sub _build_tags { ['stock'] }
1;
