package Local::Rules;
use v5.40;
use Kataron::Rules qw(add_fact add_rule);

BEGIN {
    my $module = 'Local::Settings';
    add_fact 'settings/count', [alias => $module, Count => 'Int'];
    my $setting = [call => 'Local::Settings::setting'];
    add_rule 'settings/recognize', ['recognize'], $setting;
    my %schema = (port => 'Count', host => 'Str');
    for my $key (sort keys %schema) {
        add_rule "settings/$key", [signature => $module, "[Pure](Str) -> $schema{$key}"],
            $setting, [literal => 0, $key];
    }
    add_rule 'settings/first', [signature => $module, '<T: Type>[Pure](ArrayRef<T>) -> T | Undef'],
        [call => 'Local::Settings::first'];
}
1;
