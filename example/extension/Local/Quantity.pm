package Local::Quantity;
use v5.40;
use Exporter 'import';
our @EXPORT_OK = qw(quantity_input);

sub quantity_input {
    return sub {
        my ($raw) = @_;
        die "Invalid quantity" unless defined $raw && !ref($raw) && $raw =~ /\A[0-9]{1,6}\z/;
        return 0 + $raw;
    };
}
1;
