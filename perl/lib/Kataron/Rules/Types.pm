package Kataron::Rules::Types;
use v5.40;
use parent 'Exporter';
use Kataron::Rules::Types::Value;
use Sub::Util qw(subname);
use Kataron::Rules qw(add_rule);

# Optional, experimental authoring helpers. Neither the Perl parser nor
# ordinary Kataron programs install any of these names.
our @EXPORT_OK = qw(operator Type Seq Index Key result_for type_at literal_at integer_at);
my %source = (Type => 'type', Seq => 'type', Key => 'literal', Index => 'integer');
sub Type () { 'Type' }
sub Seq () { 'Seq' }
sub Index () { 'Index' }
sub Key () { 'Key' }

sub _name ($code) {
    die "expected a named subroutine\n" unless ref($code) eq 'CODE';
    my $name = subname($code);
    die "anonymous operator\n" if $name =~ /::__ANON__\z/;
    return $name;
}

sub operator ($code, @kinds) {
    return unless Kataron::Rules::_collecting();
    _define(_name($code), \@kinds, $code);
    return 1;
}

sub _define ($name, $kinds, $code) {
    die "expected a list of input kinds for $name\n" unless ref($kinds) eq 'ARRAY';
    die "expected a subroutine for $name\n" unless ref($code) eq 'CODE';
    # The callback may close over and modify the original array.
    my $inputs = [@$kinds];
    my (@args, @params, @body);
    for my $kind (@$inputs) {
        die "invalid input kind for $name\n"
            unless defined($kind) && !ref($kind) && exists $source{$kind};
        my $id = 'p' . scalar @args;
        push @params, "$id:$kind";
        push @args, bless +{ body => \@body, id => $id }, 'Kataron::Rules::Types::Value';
    }
    my $value = $code->(@args);
    my $id = Kataron::Rules::Types::Value::slot(\@body, $value);
    add_rule("operator $name", ['operator', $name, @params], @body, ['return', $id]);
    return $inputs;
}

sub _bind_positional ($target, $name, $inputs) {
    my @sources = map { [$source{$inputs->[$_]}, $_] } 0 .. $#$inputs;
    return _bind($target, $name, scalar @$inputs, @sources);
}

sub integer_at ($index) { ['integer', $index] }
sub type_at ($index) { ['type', $index] }
sub literal_at ($index) { ['literal', $index] }
sub result_for ($target, $code, @sources) {
    return _bind($target, _name($code), undef, @sources);
}

sub _bind ($target, $name, $arity, @sources) {
    my (@args, @premises);
    push @premises, ['arity', $arity] if defined $arity;
    for my $source (@sources) {
        my ($mode, $index) = @$source;
        die "invalid operand source\n" unless $mode =~ /\A(?:type|literal|integer)\z/ && $index =~ /\A[0-9]+\z/;
        my $id = '?v' . scalar @args;
        push @args, $id;
        push @premises, [$mode, $index, $id];
    }
    add_rule("result $target $name", ['result', ['apply', $name, @args]],
        ['call', $target], @premises);
}
1;
