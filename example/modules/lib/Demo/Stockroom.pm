package Demo::Stockroom;
use v5.40;

sub latest { wantarray ? ('MUG', 42) : 42 }
sub total {
    my ($sku, @units) = @_;
    my $n = 0;
    $n += $_ for @units;
    return $n;
}
1;
