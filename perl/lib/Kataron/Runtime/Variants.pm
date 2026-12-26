package Kataron::Runtime::Variants;
use v5.40;
use Exporter 'import';
our @EXPORT_OK = qw(scalar_variant unpack_variant);

my %constructors;
sub branded ($name) { exists $constructors{$name} }

sub scalar_variant ($name, $kind) {
    no strict 'refs';
    *{$name} = Kataron::Magic::_scalar_factory($name,$kind);
    *{"$name\::unwrap"} = Kataron::Magic::_scalar_factory($name,'unwrap');
    my ($tag) = $name =~ /([^:]+)$/;
    $constructors{$name} = [$tag, *{"$name\::unwrap"}{CODE}];
}
sub unpack_variant ($v) {
    my $name = Kataron::Magic::_brand($v) // die "Kataron: missing constructor";
    my ($tag,$unwrap) = @{$constructors{$name}};
    return ($tag,$unwrap->($v));
}

1;
