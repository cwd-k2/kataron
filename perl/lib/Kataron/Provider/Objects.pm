package Kataron::Provider::Objects;
use v5.40;
use Kataron::Rules qw(add_rule add_fact);

# Model syntax independently of constraint libraries. Rules supplied by the
# project resolve object_constraint and, for coercing attributes, object_input.
sub profile ($mode, $label, $required, $initialized, @extra) {
    my $id = "object/$mode/$label";
    my @pairs = sort { $a->[0] cmp $b->[0] }
        [is => [str => $mode]], [isa => '?constraint'], @extra;
    my $conversion = grep { $_->[0] eq 'coerce' } @extra;
    my $site = [object_attribute => '?class', '?name', '?framework'];
    my $match = [object_options => '?class', '?name', '?framework', '?constraint', $id,
        $conversion ? '?converter' : 'identity'];
    add_rule "$id/options", $match, $site, [pairs => 1, \@pairs];
    my $slot = [object_slot => '?class', '?name', '?input', '?stored', $id];
    add_rule "$id/slot", $slot, $match,
        [object_constraint => '?framework', '?constraint', '?stored'],
        [object_input => '?framework', $conversion ? '?converter' : 'identity', '?stored', '?input'];
    my $self = [named => '?class'];
    my @args = ($self);
    push @args, '?input' if $mode eq 'rw';
    my $read = $initialized ? '?stored' : [maybe => '?stored'];
    add_rule "$id/method", [define => '?name', \@args, $read, 1, 0], $slot;
    add_rule "$id/new", [parameter => 'new', '?name', '?input',
        $required ? 'required' : 'optional', $self, 0], $slot;
}

UNITCHECK {
    add_fact "object/framework/$_", [object_framework => $_] for qw(Moo Mouse);
    my $attribute = [object_attribute => '?class', '?name', '?framework'];
    add_rule 'object/declaration', $attribute,
        [declaration => '?class', 'has'], [use => '?framework'],
        [object_framework => '?framework'], [arg => 0, [str => '?name']];
    add_rule 'object/recognized', ['recognize'], $attribute;
    add_rule 'object/constraint', [object_candidate => '?framework', '?constraint'],
        [object_options => '?class', '?name', '?framework', '?constraint', '?id', '?converter'];
    add_rule 'object/identity', [object_input => '?framework', 'identity', '?type', '?type'],
        [object_constraint => '?framework', '?constraint', '?type'];
    for my $type (qw(Int Num Str)) {
        add_rule "object/mouse/$type", [object_constraint => 'Mouse', [str => $type], $type],
            [object_candidate => 'Mouse', [str => $type]];
    }
    for my $mode (qw(ro rw)) {
        profile($mode, 'optional', 0, 0);
        profile($mode, 'optional-flag', 0, 0, [required => [number => 0]]);
        profile($mode, 'required', 1, 1, [required => [number => 1]]);
        profile($mode, 'coerce', 1, 1, [coerce => '?converter'], [required => [number => 1]]);
        profile($mode, 'default', 0, 1, [default => [opaque => 'anonymous_subroutine_expression']]);
        profile($mode, 'lazy', 0, 1, [builder => [str => '?builder']], [lazy => [number => 1]]);
    }
}
1;
