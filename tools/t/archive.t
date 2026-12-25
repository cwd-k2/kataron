use v5.36;
use Test::More;
use Digest::SHA qw(sha256_hex);
use File::Temp;
use Kataron::Dev::Archive;
use Kataron::Dev::IO qw(read_file write_file);

my $root = File::Temp->newdir;
local $ENV{HOME} = "$root";
for my $dir ('', 'relative') {
    local $ENV{XDG_CACHE_HOME} = $dir;
    is Kataron::Dev::Archive::cache_home(), "$root/.cache", 'relative paths fall back to HOME';
}
local $ENV{XDG_CACHE_HOME} = "$root/cache";
my $data = "fixture\0bytes";
my $sha = sha256_hex($data);
my $url = 'https://example.invalid/demo.tar.gz';
my $path = "$ENV{XDG_CACHE_HOME}/kataron/archives/$sha/demo.tar.gz";
my $requests = 0;
my $get = sub ($dir = undef, $bytes = $data) {
    Kataron::Dev::Archive::bytes($url, $sha, $dir, sub { ++$requests; $bytes });
};
eval { $get->($root) };
like $@, qr/demo\.tar\.gz/, 'offline file required';
write_file("$root/demo.tar.gz", 'bad');
eval { $get->($root) };
like $@, qr/SHA-256/, 'offline digest checked';
is $requests, 0, 'offline is authoritative';
eval { $get->(undef, 'wrong') };
like $@, qr/SHA-256/, 'bad download';
ok !-e $path, 'no cache poisoning';
is $get->(), $data, 'download';
is read_file($path), $data, 'cached';
is $get->(), $data, 'cache hit';
is $requests, 2, 'no extra fetch';
write_file($path, 'bad');
is $get->(), $data, 'repair';
is read_file($path), $data, 'replaced';
is $requests, 3, 'corruption triggers fresh download';
local $ENV{XDG_CACHE_HOME} = $path;
is $get->(), $data, 'optional cache';
done_testing;
