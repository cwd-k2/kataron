package Kataron::Keyword;
use v5.40;
use XSLoader ();
use Kataron ();
XSLoader::load('Kataron', $Kataron::VERSION);

sub enable (@names) {
    $^H{'Kataron/syntax:on'} = 1;
    $^H{"Kataron/$_"} = 1 for @names;
}

# Portable Horn terms have two shapes, an atom or a list.
sub _term ($s, $depth = 0) {
    die "Kataron: excessive term depth\n" if $depth > 24;
    $$s =~ /\G\s*(\??[A-Za-z_][A-Za-z_0-9]*(?:::[A-Za-z_]\w*)*|[0-9]+)\s*/gc
        or die "Kataron: expected term\n";
    my $key = $1;
    return $key unless $$s =~ /\G\(\s*/gc;
    my @list = ($key);
    unless ($$s =~ /\G\)\s*/gc) {
        do { push @list, _term($s, $depth + 1) } while $$s =~ /\G,\s*/gc;
        $$s =~ /\G\)\s*/gc or die "Kataron: expected )\n";
    }
    return \@list;
}

sub _clause ($kind, $body) {
    require Kataron::Rules;
    my $name;
    if ($kind ne 'goal') {
        $body =~ s/^([A-Z]\w*)\s*=\s*// or die "Kataron: expected clause name = judgment\n";
        $name = $1;
    }
    my $head = _term(\$body);
    my @premises;
    if ($kind eq 'rule' && $body =~ /\Gwhere\s+/gc) {
        do { push @premises, _term(\$body) } while $body =~ /\G,\s*/gc;
    }
    die "Kataron: unexpected clause input\n" unless pos($body) == length $body;
    return Kataron::Rules::add_goal($head) if $kind eq 'goal';
    Kataron::Rules::add_rule($name, $head, @premises);
}

sub import ($class, @args) { _register(scalar caller, 0, @args) }

sub _computed (@args) {
    die "Kataron: computed declarations require compile-time execution\n"
        unless ${^GLOBAL_PHASE} eq 'START';
    _register(scalar caller, 1, @args);
}

sub _register ($pkg, $computed, $kind, $body, @rest) {
    $body =~ s/^\s+|\s+$//g;
    $body =~ s/\s+/ /g;
    return _clause($kind, $body) if $kind =~ /\A(?:rule|fact|goal)\z/;
    if ($kind eq 'effect' || $kind eq 'instance') {
        require Kataron::Rules;
        return $kind eq 'effect' ? Kataron::Rules::add_effect(split /\s*,\s*/, $body, -1)
                                 : Kataron::Rules::add_instance($body);
    }
    return Kataron::_proof($pkg) if $kind eq 'prove';
    my ($head, $rhs) = split /\s*=\s*/, $body, 2;
    die "Kataron: expected $kind Name = ...\n" unless length($rhs // '');
    if ($computed && $kind eq 'type' && $head =~ /\A[A-Z]\w*\z/) {
        require Kataron::Rules;
        Kataron::Rules::add_fact("alias $pkg\::$head", [alias => $pkg, $head, $rhs]);
    }
    if ($kind eq 'data') {
        # Split only between constructors. A union in a payload belongs
        # to its type, including inside nested applications and records.
        my (@pairs, $depth, $start);
        $start = $depth = 0;
        for my $i (0 .. length $rhs) {
            my $ch = substr($rhs, $i, 1);
            ++$depth if $ch eq '(';
            --$depth if $ch eq ')';
            next unless $i == length($rhs) || (!$depth && $ch eq '|');
            my $ctor = substr($rhs, $start, $i - $start);
            $ctor =~ /\A\s*([A-Z]\w*)\s*(?:\((.+)\))?\s*\z/
                or die "Kataron: expected Constructor or Constructor(type)\n";
            push @pairs, $1, ($2 // '()');
            $start = $i + 1;
        }
        return Kataron::Declarations::define($pkg, $kind, $head, @pairs);
    }
    Kataron::Declarations::define($pkg, $kind, $head, $rhs, @rest);
}
1;
