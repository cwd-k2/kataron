package Typist::Syntax;
use v5.40;

# Runtime projection of src/signature.rs. Both parsers run the shared grammar
# fixtures. A callback keeps its CODE tag after the entire signature parses.
my %primitive = map { $_ => 1 } qw(Int Num Str Bool Undef Any Never Void);

sub _parser ($names, $text) {
    my @tokens = $text =~ /(<:|->|[A-Za-z_][A-Za-z0-9_]*|\S)/g;
    return bless { names => {%$names}, tokens => \@tokens, i => 0, depth => 0 }, __PACKAGE__;
}
sub _peek ($p) { $p->{tokens}[$p->{i}] // '' }
sub _eat ($p, $token) {
    return 0 unless $p->_peek eq $token;
    ++$p->{i};
    return 1;
}
sub _need ($p, $token) {
    die "Typist: expected $token near " . $p->_peek . "\n" unless $p->_eat($token);
}
sub _end ($p) {
    die "Typist: unexpected " . $p->_peek . "\n" if length $p->_peek;
}
sub _name ($p) {
    my $n = $p->_peek;
    die "Typist: expected a name\n" unless $n =~ /\A[A-Za-z_]/;
    ++$p->{i};
    return $n;
}
sub value ($names, $text) {
    my $p = _parser($names, $text);
    my $t = $p->_type;
    $p->_end;
    return $t;
}
sub _parameters ($p) {
    if ($p->_eat('<')) {
        do {
            my $n = $p->_name;
            die "Typist: invalid type parameter $n\n"
                if $n !~ /\A[A-Z]/ || $primitive{$n} || exists $p->{names}{$n};
            $p->{names}{$n} = ['var', $n];
        } while $p->_eat(',');
        $p->_need('>');
    }
}
sub _predicate ($p) {
    my $name = $p->_name;
    die "Typist: expected an uppercase predicate name\n" unless $name =~ /\A[A-Z]/;
    $p->_need('(');
    my @args;
    do { push @args, $p->_type } while $p->_eat(',');
    $p->_need(')');
    return [$name, @args];
}
sub _requirement ($p) {
    my $start = $p->{i};
    if ($p->_peek =~ /\A[A-Z]/) {
        $p->_name;
        my $predicate = $p->_peek eq '(';
        $p->{i} = $start;
        return $p->_predicate if $predicate;
    }
    my $left = $p->_type;
    die "Typist: expected a type parameter on the left of a bound\n" unless $left->[0] eq 'var';
    $p->_need('<:');
    return ['<:', $left, $p->_type];
}
sub instance ($text) {
    my $p = _parser({}, $text);
    $p->_parameters;
    my @rows = ($p->_predicate);
    if ($p->_eat('where')) {
        do { push @rows, $p->_predicate } while $p->_eat(',');
    }
    $p->_end;
    return @rows;
}
sub signature ($names, $text) {
    my $p = _parser($names, $text);
    $p->_parameters;
    my ($args, $ret) = $p->_function;
    if ($p->_eat('where')) {
        # Constraints are discharged statically. No user predicate is called.
        my %seen;
        do {
            my $start = $p->{i};
            $p->_requirement;
            my $key = join ' ', @{$p->{tokens}}[$start .. $p->{i}-1];
            die "Typist: duplicate requirement $key\n" if $seen{$key}++;
        } while $p->_eat(',');
    }
    $p->_end;
    return ($args, $ret);
}
sub _function ($p, @args) {
    if (!$p->_eat('->')) {
        $p->_need(',') if @args;
        do { push @args, $p->_type } while $p->_eat(',');
        $p->_need('->');
    }
    my $ret = $p->_type(1);
    if ($p->_eat('!')) {
        $p->_need('[');
        unless ($p->_eat(']')) {
            do { $p->_name } while $p->_eat(',');
            $p->_need(']');
        }
    }
    return (\@args, $ret);
}
sub _type ($p, $return = 0) {
    die "Typist: type nesting limit\n" if ++$p->{depth} > 48;
    my @members;
    do {
        my $t = $p->_primary;
        if ($t->[0] eq 'Void') {
            die "Typist: Void is only a return contract\n"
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
            my $key = $p->_name;
            die "Typist: duplicate field $key\n" if exists $fields{$key};
            my $optional = $p->_eat('?');
            $p->_need(':');
            $fields{$key} = [$optional, $p->_type];
        } while $p->_eat(',');
        $p->_need('}');
        return ['record', \%fields];
    }
    my $n = $p->_name;
    return [$n] if $primitive{$n};
    return $p->{names}{$n} // die "Typist: unknown type $n\n";
}
1;
