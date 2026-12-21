package Local::Rules;
use v5.40;
use Typist::Rules qw(fact rule);

BEGIN {
    my $module = 'Local::Settings';
    fact 'settings/count', [alias => $module, Count => 'Int'];
    my $setting = [call => 'Local::Settings::setting'];
    rule 'settings/recognize', ['recognize'], $setting;
    my %schema = (port => 'Count', host => 'Str');
    for my $key (sort keys %schema) {
        rule "settings/$key", [signature => $module, "Str -> $schema{$key} ![]"],
            $setting, [literal => 0, $key];
    }
    rule 'settings/first', [signature => $module, '<T> [T] -> T? ![]'],
        [call => 'Local::Settings::first'];
}
1;
