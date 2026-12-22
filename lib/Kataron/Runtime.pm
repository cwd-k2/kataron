package Kataron::Runtime;
use v5.40;
use Scalar::Util qw(blessed);
use B ();

use Kataron::Syntax ();
use Kataron::Keyword ();
sub type ($names, $s) { Kataron::Syntax::value($names, $s) }

sub matches ($t,$v,$vars) {
    my ($tag,$inner) = @$t;
    if ($tag eq 'refined') {
        return 0 unless matches($inner, $v, $vars);
        my $copy = $v;
        return !!$t->[2]->($copy);
    }
    return 1 if $tag eq 'Any';
    return !defined $v if $tag eq 'Undef';
    if ($tag eq 'var') {
        # Runtime generics preserve observable categories, not scalar provenance.
        my $cat = Kataron::Magic::_category($v);
        return ($vars->{$inner} //= $cat) eq $cat;
    }
    if ($tag eq 'union') {
        for my $member (@$t[1..$#$t]) {
            my %local = %$vars;
            if (matches($member,$v,\%local)) { %$vars = %local; return 1 }
        }
        return 0;
    }
    return 0 unless defined $v;
    if ($tag eq 'named' && $t->[2]) {
        return (Kataron::Magic::_brand($v) // '') eq $inner;
    }
    return (blessed($v)//'') eq $inner if $tag eq 'named';
    return Kataron::Data::accepts($inner,$t->[2],$v,$vars) if $tag eq 'data';
    return ref($v) eq 'CODE' if $tag eq 'CODE';
    if ($tag eq 'record') {
        return 0 unless ref($v) eq 'HASH';
        if (defined(my $row = $t->[2])) {
            my %rest = map { $_ => Kataron::Magic::_category($v->{$_}) } grep { !exists $inner->{$_} } keys %$v;
            my $bound = $vars->{$row} //= \%rest;
            return 0 if keys(%rest) != keys(%$bound)
                || grep { !exists($bound->{$_}) || $bound->{$_} ne $rest{$_} } keys %rest;
        }
        for my $k (keys %$inner) {
            my ($opt,$ty) = $inner->{$k}->@*;
            next if $opt && !exists $v->{$k};
            return 0 unless exists $v->{$k} && matches($ty,$v->{$k},$vars);
        }
        return 1;
    }
    if ($tag eq 'array' || $tag eq 'hash') {
        return 0 unless ref($v) eq ($tag eq 'array' ? 'ARRAY' : 'HASH');
        for ($tag eq 'array' ? @$v : values %$v) { return 0 unless matches($inner,$_,$vars) }
        return 1;
    }
    return Kataron::Magic::_primitive($tag, $v)
        if $tag eq 'Int' || $tag eq 'Num' || $tag eq 'Bool' || $tag eq 'Str';
    return 0;
}

sub check ($t,$v,$vars,$where) {
    my $label = $t->[0] eq 'refined' ? $t->[3] : $t->[0];
    die "Kataron: $where expected $label\n" unless matches($t,$v,$vars);
}

# Compile fixed-shape checks once. Keep the source descriptor for tied
# containers and for types with user predicates or transactional bindings.
sub _native_type ($t, $generic) {
    my ($tag,$inner) = @$t;
    return "#$inner" if $tag eq 'named' && $t->[2];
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
sub attach ($names,$pkg,$ref,$kind,$sig) {
    if ($kind eq 'SCALAR') {
        my $type = Kataron::Syntax::value($names,$sig,$parameters // []);
        tie $$ref, 'Kataron::Runtime::Scalar', $type, $current // {};
        return;
    }
    my $name = B::svref_2object($ref)->GV->NAME;
    my ($args, $ret, $params) = Kataron::Syntax::signature($names, $sig);
    # A Perl forward declaration carries a static contract but no callable body.
    return if ref(B::svref_2object($ref)->ROOT) eq 'B::NULL';
    my $full = "$pkg\::$name";
    my @native = map { _native_type($_, scalar @$params) } $ret, @$args;
    return if Kataron::Magic::_prepare($ref, $full, $params, @native);
    die "Kataron: unsupported anonymous runtime contract\n" if $name eq '__ANON__';
    no strict 'refs';
    no warnings 'redefine';
    *{$full} = sub {
        my %bindings;
        local $parameters = $params;
        local $current = \%bindings;
        die "Kataron: too many arguments to $full\n" if @_ > @$args;
        for my $i (0..$#_) {
            check($args->[$i],$_[$i],\%bindings,"$full argument ".($i+1));
        }
        # The original Perl signature enforces required/default arguments.
        if (!defined wantarray) { $ref->(@_); return }
        if (wantarray) {
            my @values = $ref->(@_);
            return () if $ret->[0] eq 'Void';
            die "Kataron: $full expected one result\n" unless @values==1;
            check($ret,$values[0],\%bindings,"$full return");
            return @values;
        }
        my $v=$ref->(@_);
        return undef if $ret->[0] eq 'Void';
        check($ret,$v,\%bindings,"$full return");
        return $v;
    };
}

package Kataron::Runtime::Scalar;
sub TIESCALAR ($class,$type,$vars) { bless {type=>$type, vars=>$vars},$class }
sub FETCH ($self) { $self->{value} }
sub STORE ($self,$value) {
    Kataron::Runtime::check($self->{type},$value,$self->{vars},'assignment');
    $self->{value}=$value;
}
1;
