package Kataron::Syntax;
use v5.40;
use Kataron::Template ();

# Runtime projection of src/signature/. Both parsers run the shared grammar
# fixtures. A callback keeps its CODE tag after the entire signature parses.
my %primitive = map { $_ => 1 } qw(Int Num Str Bool Undef Any Never Void);

sub _parser ($names, $text) {
    my @tokens = $text =~ /(<:|->|\.\.|[A-Za-z_][A-Za-z0-9_]*|\S)/g;
    return bless { names => {%$names}, vars => {}, binding => 0, tokens => \@tokens, i => 0, depth => 0 }, __PACKAGE__;
}
sub _peek ($p) { $p->{tokens}[$p->{i}] // '' }
sub _eat ($p, $token) {
    return 0 unless $p->_peek eq $token;
    ++$p->{i};
    return 1;
}
sub _need ($p, $token) {
    die "Kataron: expected $token near " . $p->_peek . "\n" unless $p->_eat($token);
}
sub _end ($p) {
    die "Kataron: unexpected " . $p->_peek . "\n" if length $p->_peek;
}
sub _name ($p) {
    my $n = $p->_peek;
    die "Kataron: expected a name\n" unless $n =~ /\A[A-Za-z_]/;
    ++$p->{i};
    return $n;
}
sub value ($names, $text, $params = []) {
    my $p = _parser($names, $text);
    $p->{vars} = {map { $_ => 1 } @$params};
    my $t = $p->_type;
    $p->_end;
    return $t;
}
sub _variable ($name) { $name =~ /\A[a-z]/ && $name ne 'where' }

sub header ($text, @words) {
    if (@words) {
        die "Kataron: expected type parameters\n" if grep { !/\A[a-z][a-zA-Z0-9_]*\z/ } @words;
        $text .= '(' . join(',', @words) . ')';
    }
    my $p = _parser({}, $text);
    my $name = $p->_name;
    my (@params, %seen);
    if ($p->_eat('(')) {
        do {
            my $v = $p->_name;
            die "Kataron: invalid type parameter $v\n" unless _variable($v) && !$seen{$v}++;
            push @params, $v;
        } while $p->_eat(',');
        $p->_need(')');
    }
    $p->_end;
    return ($name, \@params);
}
sub _binder ($p, $prefix) {
    my $name = $p->_name;
    my $key = "$prefix$name";
    die "Kataron: invalid variable $key\n" unless _variable($name);
    die "Kataron: unbound variable $key\n" unless $p->{binding} || $p->{vars}{$key};
    $p->{vars}{$key} = 1;
    return $key;
}

# An effect argument is a set term. Only callbacks in the input of the
# outermost signature can introduce a fresh effect variable.
sub _effects ($p) {
    return ['effect_var', $p->_binder('!')] unless $p->_eat('[');
    my (%labels, %tails);
    unless ($p->_eat(']')) {
        do {
            if ($p->_eat('..')) {
                die "Kataron: ambiguous input effect row\n" if $p->{binding} && keys %tails;
                $tails{$p->_binder('!')} = 1;
            } else {
                my $name = $p->_name;
                die "Kataron: expected uppercase effect label\n" unless $name =~ /\A[A-Z]/;
                $labels{$name} = 1;
            }
        } while $p->_eat(',');
        $p->_need(']');
    }
    return ['effect_var', (keys %tails)[0]] if !keys(%labels) && keys(%tails)==1;
    return ['effect_union'] if keys %tails;
    return ['effects', sort keys %labels];
}

sub _predicate ($p) {
    my $name = $p->_name;
    die "Kataron: expected an uppercase predicate name\n" unless $name =~ /\A[A-Z]/;
    $p->_need('(');
    my @args;
    do { push @args, ($p->_eat('!') ? $p->_effects : $p->_type) } while $p->_eat(',');
    $p->_need(')');
    return [$name, @args];
}
sub _requirement ($p) {
    if ($p->_eat('!')) {
        my $left = $p->_effects;
        $p->_need('<:');
        $p->_need('!');
        return ['<:', $left, $p->_effects];
    }
    my $start = $p->{i};
    if ($p->_peek =~ /\A[A-Z]/) {
        $p->_name;
        my $predicate = $p->_peek eq '(';
        $p->{i} = $start;
        return $p->_predicate if $predicate;
    }
    my $left = $p->_type;
    die "Kataron: expected a type parameter on the left of a bound\n" unless $left->[0] eq 'var';
    $p->_need('<:');
    return ['<:', $left, $p->_type];
}
sub instance ($text) {
    my $p = _parser({}, $text);
    $p->{binding} = 1;
    my @rows = ($p->_predicate);
    $p->{binding} = 0;
    if ($p->_eat('where')) {
        do { push @rows, $p->_predicate } while $p->_eat(',');
    }
    $p->_end;
    return @rows;
}
sub signature ($names, $text) {
    my $p = _parser($names, $text);
    $p->{binding} = 1;
    my ($args, $ret) = $p->_function;
    if ($p->_eat('where')) {
        # Constraints are discharged statically. No user predicate is called.
        my %seen;
        do {
            my $start = $p->{i};
            $p->_requirement;
            my $key = join ' ', @{$p->{tokens}}[$start .. $p->{i}-1];
            die "Kataron: duplicate requirement $key\n" if $seen{$key}++;
        } while $p->_eat(',');
    }
    $p->_end;
    return ($args, $ret, [keys $p->{vars}->%*]);
}
sub _function ($p, @args) {
    if (!$p->_eat('->')) {
        $p->_need(',') if @args;
        do { push @args, $p->_type } while $p->_eat(',');
        $p->_need('->');
    }
    $p->{binding} = 0 unless $p->{depth};
    my $ret = $p->_type(1);
    $p->_effects if $p->_eat('!');
    return (\@args, $ret);
}
sub _type ($p, $return = 0) {
    die "Kataron: type nesting limit\n" if ++$p->{depth} > 48;
    my @members;
    do {
        my $t = $p->_primary;
        if ($t->[0] eq 'Void') {
            die "Kataron: Void is only a return contract\n"
                unless $return && !@members && $p->_peek ne '|' && $p->_peek ne '?';
        }
        $t = ['union', $t, ['Undef']] if $p->_eat('?');
        push @members, $t;
    } while $p->_eat('|');
    --$p->{depth};
    return @members == 1 ? $members[0] : ['union', @members];
}
sub _primary ($p) {
    if ($p->_eat('(')) {
        my @args;
        push @args, $p->_type unless $p->_peek eq '->';
        return $args[0] if @args && $p->_eat(')');
        $p->_function(@args);
        $p->_need(')');
        return ['CODE'];
    }
    if ($p->_eat('[')) {
        my $t = $p->_type;
        $p->_need(']');
        return ['array', $t];
    }
    if ($p->_eat('{')) {
        return ['record', {}] if $p->_eat('}');
        my $start = $p->{i};
        my $record = 0;
        if ($p->_peek =~ /\A[A-Za-z_]/) {
            $p->_name;
            $p->_eat('?');
            $record = $p->_eat(':');
            $p->{i} = $start;
        }
        if (!$record) {
            my $t = $p->_type;
            $p->_need('}');
            return ['hash', $t];
        }
        my %fields;
        do {
            if (keys(%fields) && $p->_eat('..')) {
                my $r = $p->_binder('..');
                my $prefix = join ' ', sort keys %fields;
                die "Kataron: inconsistent field prefix for $r\n"
                    if ($p->{rows}{$r} //= $prefix) ne $prefix;
                $p->_need('}');
                return ['record', \%fields, $r];
            }
            my $key = $p->_name;
            die "Kataron: duplicate field $key\n" if exists $fields{$key};
            my $optional = $p->_eat('?');
            $p->_need(':');
            $fields{$key} = [$optional, $p->_type];
        } while $p->_eat(',');
        $p->_need('}');
        return ['record', \%fields];
    }
    my $n = $p->_name;
    return [$n] if $primitive{$n};
    if (_variable($n)) {
        die "Kataron: unbound type variable $n\n" unless $p->{binding} || $p->{vars}{$n};
        $p->{vars}{$n} = 1;
        return ['var', $n];
    }
    my $def = $p->{names}{$n} // die "Kataron: unknown type $n\n";
    return $def unless $def->[0] eq 'generic';
    $p->_need('(');
    my @args;
    do { push @args, ($p->_eat('!') ? $p->_effects : $p->_type) } while $p->_eat(',');
    $p->_need(')');
    return Kataron::Template::apply($def, \@args);
}
1;
