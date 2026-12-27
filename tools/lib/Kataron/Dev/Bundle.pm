package Kataron::Dev::Bundle;
use v5.36;
use Digest::SHA qw(sha256_hex);
use File::Basename qw(dirname);
use File::Find;
use File::Path qw(make_path);
use File::Temp;
use JSON::PP qw(decode_json);
use Kataron::Dev::IO qw(read_file write_file same);
use Exporter 'import';
our @EXPORT_OK = qw(inventory);

sub inventory () {
    my $profiles = decode_json(read_file('ext/profiles.json'));
    my @found;
    find(+{no_chdir => 1, wanted => sub { push @found, $_ if /\.pt$/ }}, 'ext/lib');
    my @registered = map { "ext/lib/$_" } map { $_->{interfaces}->@* } values %$profiles;
    same([sort @found], [sort @registered], 'registered interfaces');
    return $profiles;
}

# A release is independent of both the checker and the upstream CPAN version.
# Build beside the requested directory and publish only a complete snapshot.
sub run ($options) {
    my $output = $options->{output} // die "Specify --output for the new bundle directory\n";
    die "Destination exists: $output\n" if -e $output || -l $output;
    my $profiles = inventory();
    my %want = map { lc($_) => 1 } split /,/, $options->{profile} // '';
    my $all = !keys %want;
    my $stage = File::Temp->newdir(DIR => dirname($output));
    my @lock;
    for my $profile (sort keys %$profiles) {
        next unless $all || delete $want{lc $profile};
        die "Invalid profile name\n" unless $profile =~ /\A[A-Za-z0-9]+\z/;
        my $dist = "Kataron-$profile";
        my $release = $profiles->{$profile}{revision};
        # Perl development suffixes belong to the final fractional component.
        die "Invalid interface revision\n"
            unless $release =~ /\A[0-9]+(?:(?:\.[0-9]+)+(?:_[0-9]+)?)?\z/;
        for my $relative ($profiles->{$profile}{interfaces}->@*) {
            my $bytes = read_file("ext/lib/$relative");
            my $module = $relative =~ s/\.pt\z//r =~ s{/}{::}gr;
            die "Package mismatch for $relative\n" unless $bytes =~ /^package\s+\Q$module\E\s*;/m;
            my $path = "$stage/catalog/$dist/$release/$relative";
            make_path(dirname($path));
            write_file($path, $bytes);
            push @lock, "$module $dist $release sha256=" . sha256_hex($bytes) . "\n";
        }
    }
    die "Unknown profile: " . join(', ', sort keys %want) . "\n" if keys %want;
    write_file("$stage/kataron.interfaces.lock", join('', sort @lock));
    rename("$stage", $output) or die "Cannot publish $output: $!\n";
    say scalar(@lock), " interfaces in $output";
}
1;
