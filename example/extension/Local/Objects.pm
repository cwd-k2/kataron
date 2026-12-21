package Local::Objects;
use v5.40;
use Kataron::Rules -adapter, qw(add_rule add_fact);

BEGIN {
    add_fact 'moo',   [framework => 'Moo',   'moo_isa'];
    add_fact 'mouse', [framework => 'Mouse', 'mouse_isa'];
    add_rule 'object declaration', [attribute => '?class', '?name', '?module', '?wrapper'],
        [declaration => '?class', 'has'], [use => '?module'],
        [framework => '?module', '?wrapper'], [arg => 0, [str => '?name']];
    add_rule 'object syntax', ['recognize'],
        [attribute => '?class', '?name', '?module', '?wrapper'];
}

# Generate exact option patterns when this module has finished compiling.
UNITCHECK {
    for my $mode (qw(ro rw)) {
        for my $flag ('absent', '0', '1') {
            my $id = "$mode/$flag";
            my @options = ([is => [str => $mode]], [isa => '?constraint']);
            push @options, [required => [number => $flag]] unless $flag eq 'absent';
            my $attr = [attribute => '?class', '?name', '?module', '?wrapper'];
            add_rule "options/$id", [candidate => '?class', '?name', '?module', '?wrapper', '?constraint', $id],
                $attr, [pairs => 1, \@options];

            my $slot = [slot => '?class', '?name', '?type', $id];
            my $self = [named => '?class'];
            my @args = ($self);
            push @args, '?type' if $mode eq 'rw';
            my $required = $flag eq '1';
            my $out = $required ? '?type' : [maybe => '?type'];
            add_rule "accessor/$id", [define => '?name', \@args, $out, 1, 0], $slot;
            add_rule "constructor/$id", [parameter => 'new', '?name', '?type',
                $required ? 'required' : 'optional', $self, 0], $slot;
        }
    }
    add_rule 'wrapped constraint', [slot => '?class', '?name', '?type', '?id'],
        [candidate => '?class', '?name', '?module', '?wrap',
            [apply => '?wrap', [str => '?type']], '?id'];
    for my $type (qw(Int Num Str)) {
        add_rule "mouse/$type", [slot => '?class', '?name', $type, '?id'],
            [candidate => '?class', '?name', 'Mouse', '?wrap', [str => $type], '?id'];
    }
}
1;
