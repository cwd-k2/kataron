package Local::Effects;
use v5.40;
use Kataron::Rules qw(effect instance rule);

BEGIN {
    effect qw(Network Audit);
    instance 'Offline(![])';
    instance 'Offline(![Audit])';
    instance 'Cacheable(!e) where Offline(!e)';

    my $lookup = [call => 'Service::lookup'];
    # Unknown keys must allow the remote path. A known mode refines this bound.
    rule 'service/default', [fallback => 'Service', 'Str -> Int ![Network, Audit]'], $lookup;
    for my $mode (qw(cached remote)) {
        rule "service/mode/$mode", [signature => 'Service', 'Str -> Int ![]'],
            $lookup, [literal => 0, $mode];
    }
    rule 'service/remote', [emits => 'Network'], $lookup, [literal => 0, 'remote'];
    rule 'audit/remote', [emits => 'Audit'], [emits => 'Network'];
}
1;
