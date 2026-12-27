package Kataron::Boundary::Matcher;
use v5.40;
use Scalar::Util qw(blessed);
no warnings 'recursion';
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
# in that package has been resolved. Include inherited methods without invoking a custom isa.
sub _named ($value, $name) {
    # Lexical open returns an unblessed glob with an IO slot. Its type
    # does not imply that the handle is still open or a read will succeed.
    return defined *{$value}{IO} if $name eq 'IO::Handle' && ref($value) eq 'GLOB';
    # A directory and a stream can both be unblessed GLOBs with IO slots.
    # Query the directory position without reading or rewinding it.
    if ($name eq 'DirHandle') {
        return 0 unless ref($value) eq 'GLOB' && defined *{$value}{IO};
        local $!;
        no warnings 'io';
        return defined telldir($value);
    }
    my $class = blessed($value) // return 0;
    return $class eq $name || "main::$class" eq $name || UNIVERSAL::isa($value, $name);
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
        my $kind = +{ ARRAY=>'array', HASH=>'hash', REF=>'scalar', SCALAR=>'scalar' }->{$category};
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
    if ($tag eq 'object') {
        return 0 unless _named($v, Kataron::Contract::object_name($t));
        return 0 unless Scalar::Util::reftype($v) eq 'HASH';
        $path //= +{};
        my $id = Scalar::Util::refaddr($v);
        return 0 if $path->{active}{$id};
        local $path->{active}{$id} = 1;
        local $path->{types}[Kataron::Contract::object_slot($t)] = $t;
        return _matches($backend, Kataron::Contract::object_layout($t), +{ %$v }, $vars, $path);
    }
    if ($tag eq 'named') {
        my $name = Kataron::Contract::named_name($t);
        return _named($v, $name) if ref $v;
        my $brand = $backend->brand($v) // return 0;
        return $brand eq $name || $brand eq "main::$name";
    }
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
