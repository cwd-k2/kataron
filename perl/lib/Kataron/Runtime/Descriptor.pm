package Kataron::Runtime::Descriptor;
use v5.40;
use Exporter "import";
our @EXPORT_OK = qw(native_type scalar_variant unpack_variant);

# Compile fixed-shape checks once. Keep the source descriptor for tied
# containers and for types with user predicates or transactional bindings.
my %constructors;
sub native_type ($t, $generic) {
    my ($tag,$inner) = @$t;
    return "#$inner" if $tag eq 'variant' && exists $constructors{$inner};
    return "\$$inner" if $tag eq 'var';
    return $tag if $tag =~ /\A(?:Any|Undef|Str|Int|Num|Bool|Void|Never|CODE)\z/;
    return [$tag,$t,native_type($inner,$generic)] if $tag eq 'array';
    if ($tag eq 'record' && !defined $t->[2]) {
        my @fields;
        for my $key (sort keys %$inner) {
            my ($opt,$type) = $inner->{$key}->@*;
            push @fields, $key, $opt, native_type($type,$generic);
        }
        return [$tag,$t,@fields];
    }
    if ($tag eq 'union' && !$generic) {
        return [$tag,$t,map { native_type($_,0) } @$t[1..$#$t]];
    }
    return [$tag,$t,$t->[3]] if $tag eq 'refined';
    return [$tag,$t];
}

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
