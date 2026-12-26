package Kataron::Dev::Corpus::Source;
use v5.36;
use Archive::Tar;
use File::Basename qw(dirname basename);
use File::Path qw(make_path);
use File::Temp;
use JSON::PP qw(decode_json);
use Exporter 'import';
use Kataron::Dev::Archive;
use Kataron::Dev::IO qw(read_file write_file capture);
our @EXPORT_OK = qw(dataset extract module_path replace_once scripts member);
sub dataset ($name) { decode_json(read_file("tools/bench/corpus/$name.json")) }
sub module_path ($case, $root) {
    my $name = $case->{package} =~ s{::}{/}gr;
    return "$root/lib/$name.pm";
}
sub replace_once ($source, $old, $new) {
    die "Expected one occurrence of $old\n" unless ($source =~ s/\Q$old\E/$new/g) == 1;
    return $source;
}
sub archive ($url, $pin, $offline) {
    my $tmp = File::Temp->new;
    binmode $tmp;
    print {$tmp} Kataron::Dev::Archive::bytes($url, $pin, $offline) or die $!;
    close $tmp or die $!;
    return $tmp;
}
# Copy only regular files into the disposable workspace. Never materialize
# upstream symlinks, permissions, build scripts or archive paths directly.
sub extract ($case, $root, $offline) {
    my $url = "https://cpan.metacpan.org/authors/id/$case->{archive}";
    my $tmp = archive($url, $case->{sha256}, $offline);
    my $tar = Archive::Tar->new;
    $tar->read("$tmp", 1) or die $tar->error;
    my %extra = map { $_ => 1 } $case->{extra}->@*;
    my %only = map { $_ => 1 } ($case->{only} // [])->@*;
    my @paths;
    for my $file ($tar->get_files) {
        next unless $file->is_file;
        my $name = $file->full_path;
        die "Unsafe tar member $name\n" if $name =~ m{^/|(?:^|/)\.\.(?:/|$)|\\};
        next unless $name =~ s{^[^/]+/}{};
        next unless $name =~ m{^lib/.*\.pm$} || $extra{$name};
        next if %only && !$only{$name};
        my $path = "$root/$name";
        make_path(dirname($path));
        write_file($path, $file->get_content);
        push @paths, $path;
    }
    die "No sources in $url\n" unless @paths;
    return [sort @paths];
}
sub release ($pin) { basename($pin->{url}) =~ s/\.tar\.(?:gz|xz)$//r }
sub member ($pin, $offline, $name) {
    my $archive = archive($pin->{url}, $pin->{sha256}, $offline);
    return capture('tar', '-xOf', "$archive", '--', release($pin)."/$name");
}
sub scripts ($offline, $visit) {
    for my $pin (dataset('scripts')->@*) {
        my $archive = archive($pin->{url}, $pin->{sha256}, $offline);
        my $release = release($pin);
        for my $name ($pin->{members}->@*) {
            my $text = capture('tar', '-xOf', "$archive", '--', "$release/$name");
            die "Empty script $name\n" unless length $text;
            $visit->($release, basename($name), $text);
        }
    }
}
1;
