package Kataron::Dev::Corpus::Editor;
use v5.36;
use File::Basename qw(basename);
use File::Temp;
use Time::HiRes qw(clock_gettime CLOCK_MONOTONIC);
use POSIX qw(ceil);
use Kataron::Dev::IO qw(write_file json);
use Kataron::Dev::LSP;
use Kataron::Dev::Corpus::Source qw(dataset extract);

sub exercise ($binary, $root, $edits) {
    my $client = "$root/client.pl";
    my $provider = "$root/lib/Price.pm";
    my $source = 'package Price; sub price { 40 }';
    my $good = "use Kataron;\nmy \$price: Int = Price::price();\n";
    write_file($provider, $source);
    write_file($client, $good);
    my %times;
    Kataron::Dev::LSP::session($binary, "$root", sub ($server, $caps) {
        for my $item ([$provider, $source], [$client, $good]) {
            $server->edit($item->[0], 1, $item->[1]);
            $server->published($item->[0], 1, []);
        }
        for my $test (['client', $client, $good =~ s/Int/Str/r, $good],
                      ['provider', $provider, $source =~ s/40/'old'/r, $source]) {
            my ($kind, $path, $bad, $fixed) = @$test;
            for my $version (2 .. $edits+1) {
                my $broken = $version % 2 == 0;
                my $start = clock_gettime(CLOCK_MONOTONIC);
                $server->edit($path, $version, $broken ? $bad : $fixed);
                $server->published($client, $path eq $client ? $version : $edits+1,
                                   $broken ? [['TypeMismatch', 1]] : []);
                my $ms = 1000 * (clock_gettime(CLOCK_MONOTONIC) - $start);
                push $times{$kind}->@*, 0 + sprintf('%.2f', $ms);
                $server->published($provider, $version, []) if $path eq $provider;
            }
        }
    });
    return \%times;
}
sub run ($args) {
    my $edits = $args->{edits} // 6;
    die "Need positive break/repair pairs\n" if $edits < 2 || $edits % 2;
    my (%times, %p95);
    for my $case (dataset('releases')->@*) {
        my $root = File::Temp->newdir;
        extract($case, $root, $args->{archives});
        my $samples = exercise($args->{binary}, $root, $edits);
        push $times{$_}->@*, $samples->{$_}->@* for keys %$samples;
        say json(+{archive => basename($case->{archive}), %$samples});
    }
    for my $kind (keys %times) {
        my @sorted = sort { $a <=> $b } $times{$kind}->@*;
        $p95{$kind} = $sorted[ceil(.95 * @sorted) - 1];
    }
    say json(+{p95_ms => \%p95});
    die "Exceeded editor budget\n" if defined $args->{'budget-ms'} && grep { $_ > $args->{'budget-ms'} } values %p95;
}
1;
