use v5.40;

# No declared type for price. Each caller supplies a different shape.
package Demo::Product;
sub new   { my $class = shift; bless +{ @_ }, $class }
sub price { my $self = shift; $self->{price} }

package Example::Calls;
sub amount { my $product = shift; $product->price }
my $cost = amount(Demo::Product->new(price => 1200));
my $note = amount(Demo::Product->new(price => 'ask'));
say "$cost $note";

# A successful pattern match justifies numeric use inside this branch.
sub next_key {
    my ($key) = @_;
    return $key + 1 if $key =~ /^-?[0-9]+$/;
    return $key;
}
say next_key('41');
say next_key('blue');
