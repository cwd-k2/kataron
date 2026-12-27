package Kataron::Rules::Types;
use v5.40;
use parent 'Exporter';
use Kataron::Rules::Types::Value;
use Sub::Util qw(subname);
use Kataron::Rules qw(add_rule);

# Optional, experimental authoring helpers. Neither the Perl parser nor
# ordinary Kataron programs install any of these names.
our @EXPORT_OK = qw(operator Type Seq Index Key result_for type_at literal_at);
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
    my $name = _name($code);
    my (@args, @params, @body);
    for my $kind (@kinds) {
        die "invalid input kind\n" unless $kind =~ /\A(?:Type|Seq|Index|Key)\z/;
        my $id = 'p' . scalar @args;
        push @params, "$id:$kind";
        push @args, bless +{ body => \@body, id => $id }, 'Kataron::Rules::Types::Value';
    }
    my $value = $code->(@args);
    my $id = Kataron::Rules::Types::Value::slot(\@body, $value);
    add_rule("operator $name", ['operator', $name, @params], @body, ['return', $id]);
}

sub type_at ($index) { ['type', $index] }
sub literal_at ($index) { ['literal', $index] }
sub result_for ($target, $code, @sources) {
    my $name = _name($code);
    my (@args, @premises);
    for my $source (@sources) {
        my ($mode, $index) = @$source;
        die "invalid operand source\n" unless $mode =~ /\A(?:type|literal)\z/ && $index =~ /\A[0-9]+\z/;
        my $id = '?v' . scalar @args;
        push @args, $id;
        push @premises, [$mode, $index, $id];
    }
    add_rule("result $target $name", ['result', ['apply', $name, @args]],
        ['call', $target], @premises);
}
1;
