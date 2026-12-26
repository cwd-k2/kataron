package Kataron::Dev::Corpus::Catalog;
use v5.36;
use Cwd qw(abs_path);
use File::Find;
use File::Temp;
use Kataron::Dev::IO qw(read_file write_file same);
use JSON::PP qw(decode_json);
use Kataron::Dev::Corpus::Source qw(dataset member extract);
use Kataron::Dev::Corpus::Runner qw(check);
use Kataron::Dev::Corpus::Audit qw(errors);

sub run ($options) {
    my $lib = abs_path('ext/lib');
    my $client = abs_path('tests/fixtures/ext/catalog.pl');
    my $binary = $options->{binary};
    my @pt;
    find({no_chdir => 1, wanted => sub { push @pt, $_ if /\.pt$/ }}, $lib);
    my $types = sub ($report) {
        return { map { $_->{name} => $_->{type} } grep { $_->{file} eq $client } $report->{types}->@* };
    };
    my $raw = check($binary, [$client]);
    my $typed = check($binary, [$client], \@pt, [$lib]);
    die "Client diagnostics\n" if $raw->{errors} || $typed->{errors} || $typed->{unchecked};
    my ($before, $after) = map { $types->($_) } ($raw, $typed);
    same([sort keys %$before], [sort keys %$after], 'client declarations');
    same($before, decode_json(read_file($client =~ s/\.pl$/.raw.json/r)), 'ordinary client types');
    same($after, decode_json(read_file($client =~ s/\.pl$/.types.json/r)), 'client types');
    my $known = grep { !/Unchecked/ } values %$before;
    my $count = keys %$after;
    say "Client declarations complete $known/$count -> $count/$count, Unchecked $raw->{unchecked} -> $typed->{unchecked}";
    my $root = File::Temp->newdir;
    for my $case (dataset('releases')->@*) {
        extract($case, $root, $options->{archives}) if $case->{package} =~ /^(?:Mojo::Collection|HTTP::Status|Module::Runtime)$/;
    }
    my ($perl) = grep { $_->{url} =~ m{/perl-} } dataset('scripts')->@*;
    write_file("$root/lib/HTTP/Tiny.pm", member($perl, $options->{archives}, 'cpan/HTTP-Tiny/lib/HTTP/Tiny.pm'));
    my @modules;
    for my $pt (sort @pt) {
        my $pm = $pt =~ s{^\Q$lib\E}{$root/lib}r =~ s/\.pt$/.pm/r;
        push @modules, $pm;
        my $original = check($binary, [$pm]);
        my $paired = check($binary, [$pm, $pt]);
        same(errors($paired), errors($original), $pm);
        say "$pm errors $paired->{errors}, Unchecked $original->{unchecked} -> $paired->{unchecked}";
    }
    my $combined = check($binary, [$client, @modules], \@pt, [$lib]);
    die "Combined diagnostics\n" if $combined->{errors} || grep { $_->{file} eq $client } $combined->{diagnostics}->@*;
    same($types->($combined), $after, 'combined client types');
}
1;
