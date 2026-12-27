package Kataron::Rules::Types::DSL;
use v5.40;
use Kataron::Rules::Types ();
use Kataron::Rules::Types::Value ();
use Hash::Util::FieldHash qw(fieldhash);
use Sub::Util qw(set_subname);

# Associate signatures with the actual callable, never its spelling. A
# replacement sub with the same name must not inherit a prior declaration.
fieldhash my %operators;

sub symbol ($package, $name) {
    die "expected an unqualified declaration name\n"
        unless defined($name) && !ref($name) && $name =~ /\A[A-Za-z_][A-Za-z_0-9]*\z/;
    return "${package}::$name";
}

sub check_free ($symbol) {
    no strict 'refs';
    die "already defined: $symbol\n" if defined &$symbol;
}

sub install ($package, $verb, $declare) {
    my %exports = map { $_ => Kataron::Rules::Types->can($_) } qw(Type Seq Index Key);
    $exports{$verb} = $declare;
    # Check the entire import before installing any symbol.
    check_free(symbol($package, $_)) for sort keys %exports;
    no strict 'refs';
    for my $name (keys %exports) {
        *{symbol($package, $name)} = $exports{$name};
    }
}

sub publish ($name, $kinds, $body) {
    check_free($name);
    my $inputs = Kataron::Rules::Types::_define($name, $kinds, $body);
    my $call = set_subname($name, sub (@args) {
        return Kataron::Rules::Types::Value::invoke($name, $inputs, @args);
    });
    $operators{$call} = [$name, $inputs];
    no strict 'refs';
    *{$name} = $call;
}

sub resolve ($code) {
    die "expected a published type operator\n"
        unless ref($code) eq 'CODE' && exists $operators{$code};
    return $operators{$code}->@*;
}
1;
