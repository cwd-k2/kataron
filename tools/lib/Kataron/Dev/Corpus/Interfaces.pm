package Kataron::Dev::Corpus::Interfaces;
use v5.36;
use File::Temp;
use Kataron::Dev::IO qw(read_file write_file same);
use Kataron::Dev::Corpus::Source qw(dataset module_path extract);
use Kataron::Dev::Corpus::Runner qw(check);
use Kataron::Dev::Corpus::Audit qw(errors);

sub exercise ($case, $options) {
    my $root = File::Temp->newdir;
    extract($case, $root, $options->{archives});
    my $binary = $options->{binary};
    my $module = module_path($case, $root);
    die "Missing original in $module\n" if index(read_file($module), $case->{original}) < 0;
    my ($signature) = $case->{annotated} =~ /^(.*?)\): \Q$case->{result}\E/s or die "Missing signature\n";
    my $result = $case->{upstream_result} // $case->{result};
    my $baseline = errors(check($binary, [$module]));
    my $pt = $module =~ s/\.pm$/.pt/r;
    write_file($pt, "package $case->{package};\n$signature): $result;\n");
    my $call = join '::', $case->@{qw(package method)};
    mkdir "$root/consumer" or die $!;
    for my $test (['client.pl', [], []], ['client.pl', [$module], []], ['consumer/client.pl', [], ["$root/lib"]]) {
        my ($name, $source, $inc) = @$test;
        my $client = "$root/$name";
        write_file($client, "use $case->{package} (); my \$ok = $call($case->{valid});\nmy \$bad = $call($case->{invalid});\n");
        my $report = check($binary, [$client, @$source], [$pt], $inc);
        same(errors($report, sub ($d) { $d->{file} ne $client }), @$source ? $baseline : +{}, $call);
        my @calls = map { [$_->{line}, $_->{code}] } grep { $_->{file} eq $client } $report->{diagnostics}->@*;
        same(\@calls, [[2, $case->{negative}]], $call);
        my @types = map { $_->{type} } grep { $_->{file} eq $client && $_->{name} eq '$ok' } $report->{types}->@*;
        same(\@types, [$result], $call);
    }
}
sub run ($args) {
    my @cases = grep { $_->{original} =~ /^sub / } map { dataset($_)->@* } qw(releases survey);
    exercise($_, $args) for @cases;
    say scalar(@cases)." interfaces checked locally, alongside upstream sources and via -I";
}
1;
