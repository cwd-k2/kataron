package Kataron::Rules::Types::Value;
use v5.40;
# A symbolic operand has no Perl truth value. Never silently choose one
# side of a conditional while constructing an operation.
use overload 'bool' => sub { die "symbolic branch in type operator\n" }, fallback => 0;

sub slot ($body, $arg) {
    die "expected an operand from this definition\n"
        unless ref($arg) eq 'Kataron::Rules::Types::Value' && $arg->{body} == $body;
    return $arg->{id};
}

sub _literal ($self, $kind, $value) {
    return $value if ref $value;
    die "invalid literal $kind\n" if !defined $value || ($kind eq 'Index' && $value !~ /\A-?[0-9]+\z/);
    my $body = $self->{body};
    my $id = 'v' . scalar @$body;
    push @$body, ['const', $id, $kind, $value];
    return bless +{body => $body, id => $id}, __PACKAGE__;
}

# A published operation records one call edge. Its original Perl body
# runs only when the definition is collected, never again at each use.
sub invoke ($name, $inputs, @args) {
    die "wrong arity for $name\n" unless @args == @$inputs;
    my ($owner) = grep { ref($_) eq __PACKAGE__ } @args;
    die "expected a symbolic operand for $name\n" unless defined $owner;
    for my $i (0 .. $#args) {
        my $kind = $inputs->[$i];
        $args[$i] = $owner->_literal($kind, $args[$i]) if $kind eq 'Index' || $kind eq 'Key';
    }
    my $first = shift @args;
    slot($owner->{body}, $first);
    return $first->_emit($name, @args);
}

sub _emit ($self, $op, @args) {
    my $body = $self->{body};
    my $id = 'v' . scalar @$body;
    my @slots = map { slot($body, $_) } ($self, @args);
    push @$body, ['let', $id, $op, @slots];
    return bless +{body => $body, id => $id}, __PACKAGE__;
}

sub take ($xs, $n)       { $xs->_emit('take', $xs->_literal('Index', $n)) }
sub drop ($xs, $n)       { $xs->_emit('drop', $xs->_literal('Index', $n)) }
sub concat ($xs, $ys)    { $xs->_emit('concat', $ys) }
sub reverse ($xs)        { $xs->_emit('reverse') }
sub at ($xs, $i)         { $xs->_emit('at', $xs->_literal('Index', $i)) }
sub elements ($xs)       { $xs->_emit('elements') }
sub length ($xs)         { $xs->_emit('length') }
sub map_defined ($xs)    { $xs->_emit('map_defined') }
sub map_nullable ($xs)   { $xs->_emit('map_nullable') }
sub field ($row, $key)   { $row->_emit('field', $row->_literal('Key', $key)) }
sub join ($a, $b)        { $a->_emit('join', $b) }
sub defined ($t)         { $t->_emit('defined') }
sub nullable ($t)        { $t->_emit('nullable') }
sub add ($n, $m)         { $n->_emit('add', $n->_literal('Index', $m)) }
sub min ($n, $m)         { $n->_emit('min', $n->_literal('Index', $m)) }
sub max ($n, $m)         { $n->_emit('max', $n->_literal('Index', $m)) }
sub ceil_div ($n, $m)    { $n->_emit('ceil_div', $n->_literal('Index', $m)) }
1;
