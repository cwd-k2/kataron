package Kataron::Boundary::Matcher;
use v5.40;
use Scalar::Util qw(blessed);
BEGIN { require Kataron::Boundary::Value unless defined &Kataron::Boundary::Value::primitive }

# Bindings are immutable categories or row snapshots. Commit at the outer
# boundary only, including when a predicate dies or a tied STORE is retried.
sub matches ($type, $value, $vars) {
    my %trial = %$vars;
    return 0 unless _matches($type, $value, \%trial);
    %$vars = %trial;
    return 1;
}

# Perl can report the same stash as Foo or main::Foo once a method
# in that package has been resolved. Preserve exact nominal equality.
sub _named ($value, $name) {
    my $class = blessed($value) // return 0;
    return $class eq $name || "main::$class" eq $name;
}

sub _matches ($t,$v,$vars,$path = undef) {
    if ($t->[0] eq 'recursive') {
        $t = $path->{types}[$t->[1]] // return 0;
    }
    my ($tag,$inner) = @$t;
    if ($tag eq 'refined') {
        return 0 unless _matches($inner, $v, $vars, $path);
        my $copy = $v;
        return !!$t->[2]->($copy);
    }
    return 1 if $tag eq 'Any';
    return !defined $v if $tag eq 'Undef';
    if ($tag eq 'apply') {
        my $category = ref($v) || return 0;
        my $args = $t->[2];
        return 0 unless ($vars->{"constructor:$inner"} //= $category) eq $category;
        return _matches(['tuple_ref',$args],$v,$vars,$path) if @$args > 1;
        my $kind = { ARRAY=>'array', HASH=>'hash', REF=>'scalar', SCALAR=>'scalar' }->{$category};
        return $kind && _matches([$kind,$args->[0]],$v,$vars,$path);
    }
    if ($tag eq 'var') {
        # Runtime generics preserve observable categories, not scalar provenance.
        my $cat = Kataron::Boundary::Value::category($v);
        return ($vars->{$inner} //= $cat) eq $cat;
    }
    if ($tag eq 'union') {
        for my $member (@$t[1..$#$t]) {
            my %local = %$vars;
            if (_matches($member,$v,\%local,$path)) { %$vars = %local; return 1 }
        }
        return 0;
    }
    if ($tag eq 'intersection') {
        for my $part (@$t[1..$#$t]) { return 0 unless _matches($part,$v,$vars,$path) }
        return 1;
    }
    return 0 unless defined $v;
    if ($tag eq 'tuple' || $tag eq 'tuple_ref') {
        return 0 unless ref($v) eq 'ARRAY' && @$v == @$inner;
        for my $i (0..$#$v) {return 0 unless _matches($inner->[$i], $v->[$i], $vars, $path)}
        return 1;
    }
    if ($tag eq 'scalar') {
        return (ref($v) eq 'SCALAR' || ref($v) eq 'REF') && _matches($inner,$$v,$vars,$path);
    }
    if ($tag eq 'variant') {
        return (Kataron::Magic::_brand($v) // '') eq $inner
            if !ref($v) && defined &Kataron::Magic::_brand;
        $path //= {};
        my $slot = $t->[3];
        local $path->{types}[$slot] = $t;
        my %chain;
        while (1) {
            return 0 unless _named($v, $inner) && Scalar::Util::reftype($v) eq 'ARRAY';
            my $shape = $t->[2]{$v->[0]} // return 0;
            return 0 unless @$v == 1 + @$shape;
            return 1 unless @$shape;

            # Data constructors take one payload. Follow direct recursive
            # links iteratively, and scope cycle detection to this branch so
            # sibling branches can share the same child.
            my $id = Scalar::Util::refaddr($v);
            return 0 if $path->{active}{$id};
            my $payload = $shape->[0];
            if ($payload->[0] eq 'recursive' && $payload->[1] == $slot) {
                return 0 if $chain{$id}++;
                $v = $v->[1];
                next;
            }
            local $path->{active}{$id} = 1;
            return _matches($payload,$v->[1],$vars,$path);
        }
    }
    return _named($v, $inner) if $tag eq 'named';
    return ref($v) eq 'CODE' if $tag eq 'CODE';
    if ($tag eq 'record') {
        return 0 unless ref($v) eq 'HASH';
        if (defined(my $row = $t->[2])) {
            my %rest = map { $_ => Kataron::Boundary::Value::category($v->{$_}) } grep { !exists $inner->{$_} } keys %$v;
            my $bound = $vars->{$row} //= \%rest;
            return 0 if keys(%rest) != keys(%$bound)
                || grep { !exists($bound->{$_}) || $bound->{$_} ne $rest{$_} } keys %rest;
        }
        for my $k (keys %$inner) {
            my ($opt,$ty) = $inner->{$k}->@*;
            next if $opt && !exists $v->{$k};
            return 0 unless exists $v->{$k} && _matches($ty,$v->{$k},$vars,$path);
        }
        return 1;
    }
    if ($tag eq 'array' || $tag eq 'hash') {
        return 0 unless ref($v) eq ($tag eq 'array' ? 'ARRAY' : 'HASH');
        for ($tag eq 'array' ? @$v : values %$v) { return 0 unless _matches($inner,$_,$vars,$path) }
        return 1;
    }
    return Kataron::Boundary::Value::primitive($tag, $v)
        if $tag eq 'Int' || $tag eq 'Num' || $tag eq 'Bool' || $tag eq 'Str';
    return 0;
}

1;
