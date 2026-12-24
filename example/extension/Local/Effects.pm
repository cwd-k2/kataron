package Local::Effects;
use v5.40;
use Kataron::Rules qw(add_rule add_fact add_effect);

BEGIN {
    add_effect qw(Network Audit);
    add_fact 'offline/pure', [Offline => [effects => []]];
    add_fact 'offline/audit', [Offline => [effects => ['Audit']]];
    my $request = [Cacheable => [effects => '?labels']];
    my $premise = [Offline => [effects => '?labels']];
    add_rule 'offline/request', [want => $premise], [want => $request];
    add_rule 'cache/offline', $request, [want => $request], $premise;
    my $lookup = [call => 'Service::lookup'];
    # Unknown keys must allow the remote path. A known mode refines this bound.
    add_rule 'service/default', [fallback => 'Service', '[Network | Audit](Str) -> Int'], $lookup;
    for my $mode (qw(cached remote)) {
        add_rule "service/mode/$mode", [signature => 'Service', '[Pure](Str) -> Int'],
            $lookup, [literal => 0, $mode];
    }
    add_rule 'service/remote', [emits => 'Network'], $lookup, [literal => 0, 'remote'];
    add_rule 'audit/remote', [emits => 'Audit'], [emits => 'Network'];
}
1;
