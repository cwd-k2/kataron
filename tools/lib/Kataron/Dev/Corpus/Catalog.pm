package Kataron::Dev::Corpus::Catalog;
use v5.36;
use Cwd qw(abs_path);
use Kataron::Dev::Bundle qw(inventory);
use File::Path qw(make_path);
use File::Basename qw(dirname);
use File::Temp;
use Kataron::Dev::IO qw(read_file write_file same);
use JSON::PP qw(decode_json);
use Kataron::Dev::Corpus::Source qw(dataset member extract);
use Kataron::Dev::Corpus::Runner qw(check);
use Kataron::Dev::Corpus::Audit qw(errors key);

# A distribution may implement several packages in one file or across a
# group of files. Client-only profiles do not claim a paired source audit.
sub sources ($cases, $root, $archives) {
    my %pins = map { $_->{package} => $_ } dataset('releases')->@*;
    my ($perl) = grep { $_->{url} =~ m{/perl-} } dataset('scripts')->@*;
    my %loaded;
    for my $source (map { $_->{sources}->@* } @$cases) {
        if (my $member = $source->{core}) {
            my $path = "$root/$source->{files}[0]";
            make_path(dirname($path));
            write_file($path, member($perl, $archives, $member));
        } elsif (my $release = $source->{release}) {
            next if $loaded{$release}++;
            my $pin = $pins{$release} // die "Missing pin for $release\n";
            extract($pin, $root, $archives);
        }
    }
}

sub paired ($case, $root, $lib, $binary, $pt) {
    my (@modules, %expected);
    for my $source ($case->{sources}->@*) {
        my @pm = map { "$root/$_" } $source->{files}->@*;
        push @modules, @pm;
        my $original = check($binary, \@pm);
        # Single-source groups receive all companions. Independent sources
        # in a collection are paired with their own module paths.
        my @interfaces = @$pt;
        if (@{$case->{sources}} > 1) {
            @interfaces = map { s{^lib/(.+)\.pm$}{$lib/$1.pt}r } $source->{files}->@*;
            my %registered = map { $_ => 1 } @$pt;
            die "Unregistered companion" if grep { !$registered{$_} } @interfaces;
        }
        my $paired = check($binary, [@pm, @interfaces]);
        my $expected = errors($original);
        for my $issue (@{$source->{obligations} // []}) {
            my ($file, @details) = @$issue;
            $expected->{key("$root/$file", @details)}++;
        }
        same(errors($paired), $expected, $pm[0]);
        %expected = (%expected, %$expected);
        say "@pm errors $original->{errors} -> $paired->{errors}, Unchecked $original->{unchecked} -> $paired->{unchecked}";
    }
    return (\@modules, \%expected);
}

sub exercise ($name, $binary, $lib, $pt, $modules, $expected) {
    my $client = abs_path("tests/fixtures/ext/$name.pl");
    my $types = sub ($report) {
        return +{ map { $_->{name} => $_->{type} } grep { $_->{file} eq $client } $report->{types}->@* };
    };
    my $raw = check($binary, [$client]);
    my $typed = check($binary, [$client], $pt, [$lib], undef, '--strict');
    die "$name client diagnostics\n" if $raw->{errors} || $typed->{errors} || $typed->{unchecked};
    my ($before, $after) = map { $types->($_) } ($raw, $typed);
    same([sort keys %$before], [sort keys %$after], 'client declarations');
    same($before, decode_json(read_file($client =~ s/\.pl$/.raw.json/r)), 'ordinary client types');
    same($after, decode_json(read_file($client =~ s/\.pl$/.types.json/r)), 'client types');
    my $known = grep { !/Unchecked|Unknown/ } values %$before;
    my $count = keys %$after;
    my $complete = grep { !/Unchecked|Unknown/ } values %$after;
    my $any = grep { /\bAny\b/ } values %$after;
    die "Incomplete public types in $name\n" if $complete != $count || $any;
    say "$name declarations resolved $known/$count -> $complete/$count, Any $any, Unchecked $raw->{unchecked} -> $typed->{unchecked}";
    return unless @$modules;
    my $combined = check($binary, [$client, @$modules], $pt, [$lib]);
    same(errors($combined), $expected, 'combined obligations');
    die "Combined client diagnostics\n" if grep { $_->{file} eq $client } $combined->{diagnostics}->@*;
    same($types->($combined), $after, 'combined client types');
}

sub run ($options) {
    my $lib = abs_path('ext/lib');
    my $cases = dataset('catalog');
    my $profiles = inventory();
    same([sort map { $_->{profile} } @$cases], [sort keys %$profiles], 'audited profiles');
    my $root = File::Temp->newdir;
    sources($cases, $root, $options->{archives});
    for my $case (@$cases) {
        my @pt = map { "$lib/$_" } $profiles->{$case->{profile}}{interfaces}->@*;
        my ($modules, $expected) = paired($case, "$root", $lib, $options->{binary}, \@pt);
        exercise($_, $options->{binary}, $lib, \@pt, $modules, $expected) for $case->{clients}->@*;
    }
}
1;
