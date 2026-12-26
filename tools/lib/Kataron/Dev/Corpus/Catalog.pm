package Kataron::Dev::Corpus::Catalog;
use v5.36;
use Cwd qw(abs_path);
use File::Find;
use File::Path qw(make_path);
use File::Basename qw(dirname);
use File::Temp;
use Kataron::Dev::IO qw(read_file write_file same);
use JSON::PP qw(decode_json);
use Kataron::Dev::Corpus::Source qw(dataset member extract);
use Kataron::Dev::Corpus::Runner qw(check);
use Kataron::Dev::Corpus::Audit qw(errors key);

# Distributions and packages need not have a one-to-one correspondence.
sub sources ($cases, $root, $archives) {
    my %pins = map { $_->{package} => $_ } dataset('releases')->@*;
    my ($perl) = grep { $_->{url} =~ m{/perl-} } dataset('scripts')->@*;
    my %loaded;
    for my $source (map { $_->{sources}->@* } @$cases) {
        if (my $member = $source->{core}) {
            my $path = "$root/$source->{file}";
            make_path(dirname($path));
            write_file($path, member($perl, $archives, $member));
        } elsif (!$loaded{$source->{release}}++) {
            my $pin = $pins{$source->{release}} // die "Missing pin for $source->{release}\n";
            extract($pin, $root, $archives);
        }
    }
}

sub exercise ($case, $root, $lib, $binary) {
    my $client = abs_path("tests/fixtures/ext/$case->{client}.pl");
    my @pt = map { "$lib/$_" } map { $_->{interfaces}->@* } $case->{sources}->@*;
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
    say "$case->{client} declarations complete $known/$count -> $count/$count, Unchecked $raw->{unchecked} -> $typed->{unchecked}";
    my (@modules, %expected);
    for my $source ($case->{sources}->@*) {
        my $pm = "$root/$source->{file}";
        push @modules, $pm;
        my $original = check($binary, [$pm]);
        my $paired = check($binary, [$pm, map { "$lib/$_" } $source->{interfaces}->@*]);
        my $expected = errors($original);
        $expected->{key($pm, @$_)}++ for @{$source->{obligations} // []};
        same(errors($paired), $expected, $pm);
        %expected = (%expected, %$expected);
        say "$pm errors $original->{errors} -> $paired->{errors}, Unchecked $original->{unchecked} -> $paired->{unchecked}";
    }
    my $combined = check($binary, [$client, @modules], \@pt, [$lib]);
    same(errors($combined), \%expected, 'combined obligations');
    die "Combined client diagnostics\n" if grep { $_->{file} eq $client } $combined->{diagnostics}->@*;
    same($types->($combined), $after, 'combined client types');
}

sub run ($options) {
    my $lib = abs_path('ext/lib');
    my $cases = dataset('catalog');
    my @found;
    find({no_chdir => 1, wanted => sub { push @found, $_ if /\.pt$/ }}, $lib);
    my @registered = map { "$lib/$_" } map { $_->{interfaces}->@* } map { $_->{sources}->@* } @$cases;
    same([sort @found], [sort @registered], 'registered interfaces');
    my $root = File::Temp->newdir;
    sources($cases, $root, $options->{archives});
    exercise($_, $root, $lib, $options->{binary}) for @$cases;
}
1;
