package Local::Effects;
use v5.40;
use Kataron::Rules qw(effect instance add_rule);

effect Network, Audit;
instance Offline(![]);
instance Offline(![Audit]);
instance Cacheable(!e) where Offline(!e);

BEGIN {
    my $lookup = [call => 'Service::lookup'];
    # Unknown keys must allow the remote path. A known mode refines this bound.
    add_rule 'service/default', [fallback => 'Service', 'Str -> Int ![Network, Audit]'], $lookup;
    for my $mode (qw(cached remote)) {
        add_rule "service/mode/$mode", [signature => 'Service', 'Str -> Int ![]'],
            $lookup, [literal => 0, $mode];
    }
    add_rule 'service/remote', [emits => 'Network'], $lookup, [literal => 0, 'remote'];
    add_rule 'audit/remote', [emits => 'Audit'], [emits => 'Network'];
}
1;
