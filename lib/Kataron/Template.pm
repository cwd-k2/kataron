package Kataron::Template;
use v5.40;

# Keep definitions immutable. Substitution is simultaneous, so applying
# Pair(b, a) never substitutes a second time inside an actual argument.
sub define ($params, $body) {
    return @$params ? ['generic', $params, $body] : $body;
}

sub apply ($def, $args) {
    my (undef, $params, $body) = @$def;
    die "Kataron: expected " . @$params . " type arguments, got " . @$args . "\n"
        unless @$params == @$args;
    my %bindings;
    @bindings{@$params} = @$args;
    my $result = _subst($body, \%bindings);
    my $budget = 16384;
    _limit($result, 0, \$budget);
    return $result;
}

# Repeated parameters can make even a short alias chain very large.
sub _limit ($t, $depth, $budget) {
    die "Kataron: type expansion limit\n" if $depth >= 96 || --$$budget < 0;
    my ($tag, $inner) = @$t;
    if ($tag eq 'record') {
        _limit($_->[1], $depth+1, $budget) for values %$inner;
    } elsif ($tag eq 'array' || $tag eq 'hash' || $tag eq 'refined') {
        _limit($inner, $depth+1, $budget);
    } elsif ($tag eq 'data') {
        _limit($_, $depth+1, $budget) for $t->[2]->@*;
    } elsif ($tag eq 'union') {
        _limit($_, $depth+1, $budget) for @$t[1..$#$t];
    }
}

sub _subst ($type, $env) {
    my ($tag, $inner) = @$type;
    return $env->{$inner} if $tag eq 'var';
    return [$tag, _subst($inner, $env)] if $tag eq 'array' || $tag eq 'hash';
    return [$tag, map { _subst($_, $env) } @$type[1..$#$type]] if $tag eq 'union';
    return [$tag, $inner, [map { _subst($_, $env) } $type->[2]->@*]] if $tag eq 'data';
    if ($tag eq 'record') {
        my %fields;
        for my $k (keys %$inner) {
            my ($optional, $value) = $inner->{$k}->@*;
            $fields{$k} = [$optional, _subst($value, $env)];
        }
        return [$tag, \%fields];
    }
    return $type;
}
1;
