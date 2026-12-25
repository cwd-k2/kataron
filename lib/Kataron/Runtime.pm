package Kataron::Runtime;
use v5.40;
use Kataron ();
die "Kataron: native output requires a Magic v2 build (see docs/reference/magic.md)\n"
    unless defined &Kataron::Magic::native;
use Kataron::Optree ();
use Kataron::Boundary ();
*matches = \&Kataron::Boundary::matches;
*check = \&Kataron::Boundary::check;
# Compile fixed-shape checks once. Keep the source descriptor for tied
# containers and for types with user predicates or transactional bindings.
my %constructors;
sub _native_type ($t, $generic) {
    my ($tag,$inner) = @$t;
    return "#$inner" if $tag eq 'variant' && exists $constructors{$inner};
    return "\$$inner" if $tag eq 'var';
    return $tag if $tag =~ /\A(?:Any|Undef|Str|Int|Num|Bool|Void|Never|CODE)\z/;
    return [$tag,$t,_native_type($inner,$generic)] if $tag eq 'array';
    if ($tag eq 'record' && !defined $t->[2]) {
        my @fields;
        for my $key (sort keys %$inner) {
            my ($opt,$type) = $inner->{$key}->@*;
            push @fields, $key, $opt, _native_type($type,$generic);
        }
        return [$tag,$t,@fields];
    }
    if ($tag eq 'union' && !$generic) {
        return [$tag,$t,map { _native_type($_,0) } @$t[1..$#$t]];
    }
    return [$tag,$t,$t->[3]] if $tag eq 'refined';
    return [$tag,$t];
}

our ($parameters, $current);
# The compiler supplies descriptors. No source grammar is interpreted here.
my (%plans, %hooks, %guards);
sub plan ($id, @args) { $plans{$id} = \@args }
sub guard ($id,$type) { $guards{$id} = $type }
sub attach ($ref,$id) {
    my ($name,$params,@types) = @{delete($plans{$id}) // die "Kataron: missing CV plan"};
    my @native = map { _native_type($_, scalar @$params) } @types;
    Kataron::Optree::register($ref);
    die "Kataron: cannot install native contract for $name\n"
        unless Kataron::Magic::_prepare($ref,$name,$params,@native);
}

sub import ($class) {
    my $pkg = caller;
    $^H{'Kataron/runtime'} = 1;
    return if exists $hooks{$pkg};
    for my $kind (qw(CODE SCALAR)) {
        no strict 'refs';
        no warnings 'redefine';
        my $hook = join "::", $pkg, "MODIFY_" . $kind . "_ATTRIBUTES";
        my $previous = *{$hook}{CODE};
        *{$hook} = sub ($target, $ref, @attrs) {
            my @rest;
            for (@attrs) {
                if ($kind eq 'CODE' && /\AKataronPlan\((\d+_\d+)\)\z/) {
                    attach($ref,$1);
                } elsif ($kind eq 'SCALAR' && /\AKataronSlot\((Int|Num|Str|Bool|Undef)\)\z/) {
                    tie $$ref, 'Kataron::Runtime::Scalar', [$1], {};
                } elsif ($kind eq 'SCALAR' && /\AKataronGuard\((\d+_[a-f0-9]+)\)\z/) {
                    tie $$ref, 'Kataron::Runtime::Scalar', $guards{$1}, $current // {};
                } else { push @rest, $_ }
            }
            return $previous && @rest ? $previous->($target, $ref, @rest) : @rest;
        };
        $hooks{$pkg} = $previous ? 0 : *{$hook}{CODE} if $kind eq 'SCALAR';
    }
}
sub owns_scalar_hook ($pkg) {
    no strict 'refs';
    return $hooks{$pkg} && $hooks{$pkg} == *{"$pkg\::MODIFY_SCALAR_ATTRIBUTES"}{CODE};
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

package Kataron::Runtime::Scalar;
sub TIESCALAR ($class,$type,$vars) { bless {type=>$type, vars=>$vars},$class }
sub FETCH ($self) { $self->{value} }
sub STORE ($self,$value) {
    Kataron::Runtime::check($self->{type},$value,$self->{vars},'assignment');
    $self->{value}=$value;
}
1;
