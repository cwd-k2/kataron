package Kataron::Runtime::Variants;
use v5.40;
use Exporter 'import';
our @EXPORT_OK = qw(scalar_variant);
use Kataron::Runtime::Registry ();

sub scalar_variant ($name, $kind) {
    no strict 'refs';
    *{$name} = Kataron::Magic::_scalar_factory($name,$kind);
    *{"$name\::unwrap"} = Kataron::Magic::_scalar_factory($name,'unwrap');
    Kataron::Runtime::Registry::instance()->remember_constructor($name, *{"$name\::unwrap"}{CODE});
}
sub unpack_variant ($v) {
    my $name = Kataron::Magic::_brand($v) // die "Kataron: missing constructor";
    my $unwrap = Kataron::Runtime::Registry::instance()->constructor($name)
        // die "Kataron: expired constructor $name";
    my ($tag) = $name =~ /([^:]+)$/;
    return ($tag, $unwrap->($v));
}
1;
