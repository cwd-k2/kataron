package Kataron::Dev::Archive;
use v5.36;
use Digest::SHA qw(sha256_hex);
use File::Basename qw(basename dirname);
use File::Path qw(make_path);
use File::Temp;
use Kataron::Dev::IO qw(capture read_file);

sub cache_home () {
    my $xdg = $ENV{XDG_CACHE_HOME} // '';
    return $xdg if $xdg =~ m{^/};
    my $home = $ENV{HOME} // (getpwuid $<)[7];
    return defined $home && $home =~ m{^/} ? "$home/.cache" : undef;
}
sub verified ($data, $digest, $name) {
    die "SHA-256 mismatch for $name\n" unless sha256_hex($data) eq $digest;
    return $data;
}
sub store ($path, $bytes) {
    my $dir = dirname($path);
    make_path($dir, +{ mode => 0700 });
    my $tmp = File::Temp->new(DIR => $dir);
    binmode $tmp;
    print {$tmp} $bytes or die $!;
    close $tmp or die $!;
    rename $tmp->filename, $path or die $!;
}
sub download ($url) {
    return capture(qw(curl --fail --silent --show-error --location --max-time 60 --proto =https --), $url);
}
sub bytes ($url, $digest, $offline = undef, $fetch = \&download) {
    my $name = basename($url);
    die "Invalid archive pin\n" unless $name =~ /^[\w-][\w.-]*$/ && $digest =~ /^[a-f0-9]{64}$/;
    return verified(read_file("$offline/$name"), $digest, $name) if defined $offline;
    my $home = cache_home();
    my $path = defined $home ? "$home/kataron/archives/$digest/$name" : undef;
    if (defined $path && -f $path) {
        my $data = eval { verified(read_file($path), $digest, $name) };
        return $data if defined $data;
    }
    my $data = verified($fetch->($url), $digest, $name);
    eval { store($path, $data) } if defined $path; # Cache is optional.
    return $data;
}
1;
