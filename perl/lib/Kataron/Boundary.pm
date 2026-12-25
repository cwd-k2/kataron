# Shared by Magic fallback and the standalone Perl emitter.
package Kataron::Boundary;
use v5.40;
use Scalar::Util qw(blessed looks_like_number);
use builtin qw(is_bool created_as_number);
no warnings "experimental::builtin";

sub _category ($v) {
    return Kataron::Magic::_category($v) if defined &Kataron::Magic::_category;
    return 'Undef' unless defined $v;
    return 'Bool' if is_bool($v);
    # Generic identity is independent of coercibility at a numeric boundary.
    return ref($v) || (created_as_number($v) || Scalar::Util::isdual($v) ? 'Num' : 'Str');
}

sub _primitive ($tag, $v) {
    return Kataron::Magic::_primitive($tag,$v) if defined &Kataron::Magic::_primitive;
    return 0 if ref $v || !defined $v;
    return 1 if $tag eq 'Str';
    return is_bool($v) if $tag eq 'Bool';
    return 0 unless looks_like_number($v);
    return $tag eq 'Num' || ($v !~ /inf|nan/i && int($v) == $v);
}

sub matches ($t,$v,$vars,$path = undef) {
    if ($t->[0] eq 'recursive') {
        $t = $path->{types}[$t->[1]] // return 0;
    }
    my ($tag,$inner) = @$t;
    if ($tag eq 'refined') {
        return 0 unless matches($inner, $v, $vars, $path);
        my $copy = $v;
        return !!$t->[2]->($copy);
    }
    return 1 if $tag eq 'Any';
    return !defined $v if $tag eq 'Undef';
    if ($tag eq 'apply') {
        my $category = ref($v) || return 0;
        my $args = $t->[2];
        return 0 unless ($vars->{"constructor:$inner"} //= $category) eq $category;
        return matches(['tuple_ref',$args],$v,$vars,$path) if @$args > 1;
        my $kind = { ARRAY=>'array', HASH=>'hash', REF=>'scalar', SCALAR=>'scalar' }->{$category};
        return $kind && matches([$kind,$args->[0]],$v,$vars,$path);
    }
    if ($tag eq 'var') {
        # Runtime generics preserve observable categories, not scalar provenance.
        my $cat = _category($v);
        return ($vars->{$inner} //= $cat) eq $cat;
    }
    if ($tag eq 'union') {
        for my $member (@$t[1..$#$t]) {
            my %local = %$vars;
            if (matches($member,$v,\%local,$path)) { %$vars = %local; return 1 }
        }
        return 0;
    }
    if ($tag eq 'intersection') {
        for my $part (@$t[1..$#$t]) { return 0 unless matches($part,$v,$vars,$path) }
        return 1;
    }
    return 0 unless defined $v;
    if ($tag eq 'tuple' || $tag eq 'tuple_ref') {
        return 0 unless ref($v) eq 'ARRAY' && @$v == @$inner;
        for my $i (0..$#$v) {return 0 unless matches($inner->[$i], $v->[$i], $vars, $path)}
        return 1;
    }
    if ($tag eq 'scalar') {
        return (ref($v) eq 'SCALAR' || ref($v) eq 'REF') && matches($inner,$$v,$vars,$path);
    }
    if ($tag eq 'variant') {
        return (Kataron::Magic::_brand($v) // '') eq $inner
            if !ref($v) && defined &Kataron::Magic::_brand;
        $path //= {};
        my $slot = $t->[3];
        local $path->{types}[$slot] = $t;
        my %chain;
        while (1) {
            return 0 unless (blessed($v)//'') eq $inner && Scalar::Util::reftype($v) eq 'ARRAY';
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
            return matches($payload,$v->[1],$vars,$path);
        }
    }
    return (blessed($v)//'') eq $inner if $tag eq 'named';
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
            return 0 unless exists $v->{$k} && matches($ty,$v->{$k},$vars,$path);
        }
        return 1;
    }
    if ($tag eq 'array' || $tag eq 'hash') {
        return 0 unless ref($v) eq ($tag eq 'array' ? 'ARRAY' : 'HASH');
        for ($tag eq 'array' ? @$v : values %$v) { return 0 unless matches($inner,$_,$vars,$path) }
        return 1;
    }
    return _primitive($tag, $v)
        if $tag eq 'Int' || $tag eq 'Num' || $tag eq 'Bool' || $tag eq 'Str';
    return 0;
}

sub check ($t,$v,$vars,$where) {
    my $label = $t->[0] eq 'refined' ? $t->[3] : $t->[0];
    die "Kataron: $where expected $label\n" unless matches($t,$v,$vars);
}

sub checked ($type,$vars,$label,$value) {
    check($type,$value,$vars,$label);
    return $value unless $type->[0] eq 'CODE' && defined $type->[1];
    my ($args,$result) = @$type[1,2];
    return sub {
        my @actual = @_;
        die "Kataron: $label callback arity\n" unless @actual == @$args;
        my %call = %$vars;
        for my $i (0..$#actual) {
            $actual[$i] = checked($args->[$i],\%call,"$label callback argument $i",$actual[$i]);
        }
        return invoke($result,\%call,"$label callback result",sub { $value->(@actual) });
    };
}

sub invoke ($type,$vars,$label,$body) {
    return $body->() if !defined(wantarray) || $type->[0] eq 'Any';
    if ($type->[0] eq 'Void') { $body->(); return }
    if ($type->[0] eq 'tuple') {
        die "Kataron: $label requires list context\n" unless wantarray;
        my @result = $body->();
        check($type,\@result,$vars,$label);
        return @result;
    }
    if (wantarray) {
        my @result=$body->();
        die "Kataron: $label expected one result\n" unless @result == 1;
        return checked($type,$vars,$label,$result[0]);
    }
    return checked($type,$vars,$label,scalar $body->());
}

sub dispatch ($value,%arms) {
    my ($tag,@payload)=ref($value) ? @$value : Kataron::Runtime::unpack_variant($value);
    die "Kataron: missing arm $tag\n" unless $arms{$tag};
    return $arms{$tag}->(@payload);
}
sub validate ($type,$ok,$err,$v) {
    return matches($type,$v,+{}) ? $ok->($v) : $err->(bless [],'ValidationError');
}
1;
