use v5.40;

package Demo::Label {
    use Moo::Role;
    requires 'sku';
    sub label($self) { 'item:' . $self->sku }
}

package Demo::Stock {
    use Moo;
    use Types::Standard qw(Str);
    has sku => (is => 'ro', required => 1, isa => Str);
    with 'Demo::Label';
}

package Example::Roles;
my $item = Demo::Stock->new(sku => 'MUG');
say $item->label;
