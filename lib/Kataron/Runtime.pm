package Kataron::Runtime;
use v5.40;
use Scalar::Util qw(blessed looks_like_number);
use B ();
no warnings "experimental::builtin";

use Kataron::Syntax ();
sub type ($names, $s) { Kataron::Syntax::value($names, $s) }

sub _category ($v) {
    return !defined($v) ? 'Undef' : ref($v) || (looks_like_number($v) ? 'Num' : 'Str');
}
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
        my $cat = _category($v);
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
    return (blessed($v)//'') eq $inner if $tag eq 'named';
    return Kataron::Data::accepts($inner,$t->[2],$v,$vars) if $tag eq 'data';
    return ref($v) eq 'CODE' if $tag eq 'CODE';
    if ($tag eq 'record') {
        return 0 unless ref($v) eq 'HASH';
        if (defined(my $row = $t->[2])) {
            my %rest = map { $_ => _category($v->{$_}) } grep { !exists $inner->{$_} } keys %$v;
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
    return 0 if ref $v;
    return 1 if $tag eq 'Str';
    return builtin::is_bool($v) if $tag eq 'Bool';
    return looks_like_number($v) if $tag eq 'Num';
    return looks_like_number($v) && $v !~ /inf|nan/i && int($v)==$v if $tag eq 'Int';
    return 0;
}

sub check ($t,$v,$vars,$where) {
    my $label = $t->[0] eq 'refined' ? $t->[3] : $t->[0];
    die "Kataron: $where expected $label\n" unless matches($t,$v,$vars);
}

our ($parameters, $current);
sub attach ($names,$pkg,$ref,$kind,$sig) {
    if ($kind eq 'SCALAR') {
        my $type = Kataron::Syntax::value($names,$sig,$parameters // []);
        tie $$ref, 'Kataron::Runtime::Scalar', $type, $current // {};
        return;
    }
    my $name = B::svref_2object($ref)->GV->NAME;
    die "Kataron: -runtime requires named functions\n" if $name eq '__ANON__';
    my ($args, $ret, $params) = Kataron::Syntax::signature($names, $sig);
    # A Perl forward declaration carries a static contract but no callable body.
    return if ref(B::svref_2object($ref)->ROOT) eq 'B::NULL';
    my $full = "$pkg\::$name";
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
