package Kataron::Boundary::Matcher;
use v5.40;
use Scalar::Util qw(blessed);
BEGIN { require Kataron::Contract unless defined &Kataron::Contract::valid }

# Bindings are immutable categories or row snapshots. Commit at the outer
# boundary only, including when a predicate dies or a tied STORE is retried.
sub matches ($backend, $type, $value, $vars) {
    my %trial = %$vars;
    return 0 unless _matches($backend, $type, $value, \%trial);
    %$vars = %trial;
    return 1;
}

# Perl can report the same stash as Foo or main::Foo once a method
# in that package has been resolved. Preserve exact nominal equality.
sub _named ($value, $name) {
    my $class = blessed($value) // return 0;
    return $class eq $name || "main::$class" eq $name;
}

sub _matches ($backend, $t,$v,$vars,$path = undef) {
    return 0 unless Kataron::Contract::valid($t);
    if (Kataron::Contract::is_recursive($t)) {
        $t = $path->{types}[Kataron::Contract::recursive_slot($t)] // return 0;
    }
    my $tag = Kataron::Contract::kind($t);
    if ($tag eq 'refined') {
        return 0 unless _matches($backend, Kataron::Contract::refined_base($t), $v, $vars, $path);
        my $copy = $v;
        return !!Kataron::Contract::refined_predicate($t)->($copy);
    }
    return 1 if $tag eq 'Any';
    return !defined $v if $tag eq 'Undef';
    if ($tag eq 'apply') {
        my $category = ref($v) || return 0;
        my $args = Kataron::Contract::apply_args($t);
        my $inner = Kataron::Contract::apply_constructor($t);
        return 0 unless ($vars->{"constructor:$inner"} //= $category) eq $category;
        return _matches($backend, ['tuple_ref',$args],$v,$vars,$path) if @$args > 1;
        my $kind = { ARRAY=>'array', HASH=>'hash', REF=>'scalar', SCALAR=>'scalar' }->{$category};
        return $kind && _matches($backend, [$kind,$args->[0]],$v,$vars,$path);
    }
    if ($tag eq 'var') {
        # Runtime generics preserve observable categories, not scalar provenance.
        my $cat = $backend->category($v);
        my $inner = Kataron::Contract::var_name($t);
        return ($vars->{$inner} //= $cat) eq $cat;
    }
    if ($tag eq 'union') {
        for my $member (Kataron::Contract::union_members($t)) {
            my %local = %$vars;
            if (_matches($backend, $member,$v,\%local,$path)) { %$vars = %local; return 1 }
        }
        return 0;
    }
    if ($tag eq 'intersection') {
        for my $part (Kataron::Contract::intersection_members($t)) { return 0 unless _matches($backend, $part,$v,$vars,$path) }
        return 1;
    }
    return 0 unless defined $v;
    if ($tag eq 'tuple' || $tag eq 'tuple_ref') {
        my $inner = $tag eq 'tuple' ? Kataron::Contract::tuple_items($t) : Kataron::Contract::tuple_ref_items($t);
        return 0 unless ref($v) eq 'ARRAY' && @$v == @$inner;
        for my $i (0..$#$v) {return 0 unless _matches($backend, $inner->[$i], $v->[$i], $vars, $path)}
        return 1;
    }
    if ($tag eq 'scalar') {
        return (ref($v) eq 'SCALAR' || ref($v) eq 'REF') && _matches($backend, Kataron::Contract::scalar_item($t),$$v,$vars,$path);
    }
    if ($tag eq 'variant') {
        my $inner = Kataron::Contract::variant_name($t);
        return ($backend->brand($v) // '') eq $inner unless ref $v;
        $path //= {};
        my $slot = Kataron::Contract::variant_slot($t);
        local $path->{types}[$slot] = $t;
        my %chain;
        while (1) {
            return 0 unless _named($v, $inner) && Scalar::Util::reftype($v) eq 'ARRAY';
            my $shape = Kataron::Contract::variant_cases($t)->{$v->[0]} // return 0;
            return 0 unless @$v == 1 + @$shape;
            return 1 unless @$shape;

            # Data constructors take one payload. Follow direct recursive
            # links iteratively, and scope cycle detection to this branch so
            # sibling branches can share the same child.
            my $id = Scalar::Util::refaddr($v);
            return 0 if $path->{active}{$id};
            my $payload = $shape->[0];
            if (Kataron::Contract::is_recursive($payload) && Kataron::Contract::recursive_slot($payload) == $slot) {
                return 0 if $chain{$id}++;
                $v = $v->[1];
                next;
            }
            local $path->{active}{$id} = 1;
            return _matches($backend, $payload,$v->[1],$vars,$path);
        }
    }
    return _named($v, Kataron::Contract::named_name($t)) if $tag eq 'named';
    return ref($v) eq 'CODE' if $tag eq 'CODE';
    if ($tag eq 'record') {
        return 0 unless ref($v) eq 'HASH';
        my $inner = Kataron::Contract::record_fields($t);
        if (defined(my $row = Kataron::Contract::record_row($t))) {
            my %rest = map { $_ => $backend->category($v->{$_}) } grep { !exists $inner->{$_} } keys %$v;
            my $bound = $vars->{$row} //= \%rest;
            return 0 if keys(%rest) != keys(%$bound)
                || grep { !exists($bound->{$_}) || $bound->{$_} ne $rest{$_} } keys %rest;
        }
        for my $k (keys %$inner) {
            my $field = $inner->{$k};
            next if Kataron::Contract::field_optional($field) && !exists $v->{$k};
            my $ty = Kataron::Contract::field_value($field);
            return 0 unless exists $v->{$k} && _matches($backend, $ty,$v->{$k},$vars,$path);
        }
        return 1;
    }
    if ($tag eq 'array' || $tag eq 'hash') {
        return 0 unless ref($v) eq ($tag eq 'array' ? 'ARRAY' : 'HASH');
        my $inner = $tag eq 'array' ? Kataron::Contract::array_item($t) : Kataron::Contract::hash_item($t);
        for ($tag eq 'array' ? @$v : values %$v) { return 0 unless _matches($backend, $inner, $_, $vars, $path) }
        return 1;
    }
    return $backend->primitive($tag, $v)
        if $tag eq 'Int' || $tag eq 'Num' || $tag eq 'Bool' || $tag eq 'Str';
    return 0;
}

1;
