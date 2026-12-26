package Kataron::Runtime::Descriptor;
use v5.40;
use Kataron::Runtime::Variants ();
use Exporter "import";
our @EXPORT_OK = qw(native_type);

# Compile fixed-shape checks once. Keep the source descriptor for tied
# containers and for types with user predicates or transactional bindings.

sub native_type ($t, $generic) {
    my ($tag,$inner) = @$t;
    return "#$inner" if $tag eq 'variant' && Kataron::Runtime::Variants::branded($inner);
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

1;
