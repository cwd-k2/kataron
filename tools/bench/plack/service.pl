use v5.36;
use Test::More;
use File::Temp;
use Test::TCP;
use HTTP::Server::PSGI;
use HTTP::Request::Common qw(GET HEAD POST);
use Plack::Middleware::Lint;
use Plack::Test;
use Plack::Util ();
use ParcelDesk::Relay ();

my $root = File::Temp->newdir;
local $ENV{PARCEL_DIR} = "$root";
sub load_app () { Plack::Util::load_psgi('example/parcel/service.psgi') }
sub client () { Plack::Test->create(Plack::Middleware::Lint->wrap(load_app())) }
sub bytes ($file) {
    open my $in, '<:raw', "$ENV{PARCEL_DIR}/$file" or die $!;
    local $/;
    return scalar <$in>;
}
my $client = client();
my $path = '/parcels/PK-2';
is $client->request(GET('/events'))->content, '', 'empty history';
is $client->request(POST($path))->code, 201, 'commit registration';
is $client->request(POST("$path/deliver"))->code, 409, 'reject skip';
is $client->request(GET("/archive"))->content, "$path\n", 'rejected requests do not commit';
is client()->request(GET($path))->content, "registered\n", 'fresh application opens database';
is client()->request(HEAD($path))->content, '', 'no HEAD body';
is client()->request(POST("$path/dispatch"))->code, 200, 'next state';
my $two = "$path\n$path/dispatch\n";
is $client->request(GET("/archive"))->content, $two, 'ordered paths';
my $env = GET('http://localhost/events')->to_psgi;
my $app = load_app();
my $delayed = $app->($env);
is ref $delayed, 'CODE', 'streaming uses a delayed responder';
my @chunks;
my $closed = 0;
$delayed->(sub ($head) {
    is scalar @$head, 2, 'stream start omits body';
    is $head->[0], 200, 'stream status';
    return Plack::Util::inline_object(
        write => sub { push @chunks, $_[0] },
        close => sub { $closed++ },
    );
});
is_deeply \@chunks, ["$path\n","$path/dispatch\n"], 'one chunk per committed event';
is $closed, 1, 'writer closed exactly once';
is $client->request(GET('/events'))->content, $two, 'stream through Lint';
is $client->request(HEAD('/events'))->content, '', 'HEAD feed';
is $client->request(POST('/events'))->code, 405, 'read only';
$env->{'psgi.streaming'} = 0;
is_deeply $app->($env)->[2], [$two], 'buffered fallback';
my $archive = $app->(GET('http://localhost/archive')->to_psgi)->[2];
ok Plack::Util::is_real_fh($archive), 'filehandle body';
is $client->request(POST("$path/deliver"))->code, 200, 'commit while reader holds old generation';
is join('', <$archive>), $two, 'consistent old generation';
close $archive;
my $three = "$two$path/deliver\n";
is $client->request(GET('/archive'))->content, $three, 'new archive';
is $client->request(HEAD('/archive'))->content, '', 'HEAD archive';

# Only the loopback listener is used for the external service.
delete local @ENV{qw(http_proxy https_proxy all_proxy HTTP_PROXY HTTPS_PROXY ALL_PROXY)};
local $ENV{no_proxy} = '127.0.0.1,localhost';
my $server = Test::TCP->new(code => sub ($port) {
    my $fail = 1;
    HTTP::Server::PSGI->new(host => '127.0.0.1', port => $port)->run(sub ($env) {
        my $id = $env->{HTTP_IDEMPOTENCY_KEY};
        my $body = '';
        $env->{'psgi.input'}->read($body, $env->{CONTENT_LENGTH});
        open my $out, '>>:raw', "$root/received" or die $!;
        print {$out} "$id $body";
        close($out) or die $!;
        my $status = $id eq 'parcel-2' && $fail-- ? 503 : 200;
        return [$status, ['Content-Type'=>'text/plain'], ['ack']];
    });
});
local $ENV{PARCEL_WEBHOOK} = 'http://127.0.0.1:' . $server->port . '/sink';
sub deliver () { ParcelDesk::Relay::deliver("$root", $ENV{PARCEL_WEBHOOK}) }
eval { deliver() };
like $@, qr/delivery failed at event 2: 503/, 'negative acknowledgement';
is bytes('cursor'), "1\n", 'checkpoint covers successful prefix only';
is system($^X, '-Iexample/parcel/lib', 'example/parcel/bin/relay.pl'), 0, 'retry in another process';
is bytes('cursor'), "3\n", 'completed prefix';
is deliver(), 0, 'caught up';
is bytes('received'), "parcel-1 $path\nparcel-2 $path/dispatch\nparcel-2 $path/dispatch\nparcel-3 $path/deliver\n",
    'retry uses same delivery key and preserves order';
undef $server;

my @snapshot;
my $live = $app->(GET('http://localhost/events')->to_psgi);
$live->(sub ($head) {
    is client()->request(POST('/parcels/LIVE'))->code, 201, 'writer can commit inside responder';
    return Plack::Util::inline_object(
        write => sub { push @snapshot, $_[0] },
        close => sub { },
    );
});
is join('', @snapshot), $three, 'stream stays within its initial sequence bound';
is $client->request(GET('/archive'))->content, "$three/parcels/LIVE\n", 'next request sees concurrent commit';

my @children;
for (1..3) {
    my $pid = fork // die $!;
    if (!$pid) {
        require POSIX;
        POSIX::_exit(client()->request(POST("/parcels/C-$_"))->code == 201 ? 0 : 1);
    }
    push @children, $pid;
}
for my $child (@children) {
    waitpid $child, 0;
    is $?, 0, 'writer exited successfully';
}
for (1..3) {
    is client()->request(GET("/parcels/C-$_"))->content, "registered\n", "writer $_ persisted";
}
my @rivals;
for (1..3) {
    my $pid = fork // die $!;
    if (!$pid) {
        require POSIX;
        my $code = client()->request(POST('/parcels/RACE'))->code;
        POSIX::_exit($code == 201 ? 0 : $code == 409 ? 1 : 2);
    }
    push @rivals, $pid;
}
my @results = map { waitpid $_, 0; $? } @rivals;
is_deeply [sort @results], [0, 256, 256], 'one writer wins a duplicate registration';
my $rows = $client->request(GET('/archive'))->content;
is scalar(() = $rows =~ m{^/parcels/RACE$}mg), 1, 'one committed transition';

for my $bad ("$path", "$path/dispatch\n", "$path\n$path\n", "$path\n/unknown\n") {
    my $dir = File::Temp->newdir;
    local $ENV{PARCEL_DIR} = "$dir";
    ParcelDesk::Relay::publish("$dir/events", $bad);
    is client()->request(POST($path))->code, 500, 'reject damaged journal';
    is bytes('events'), $bad, 'keep failed generation for recovery';
    ParcelDesk::Relay::publish("$dir/events", $three);
    is client()->request(GET('/archive'))->content, $three, 'migration retries without a partial prefix';
    is client()->request(POST('/parcels/NEW'))->code, 201, 'write after migration';
    is bytes('events'), $three, 'original file retained unchanged';
    is client()->request(GET('/archive'))->content, "$three/parcels/NEW\n", 'restart skips migration';
}
ParcelDesk::Relay::publish("$root/cursor", "99\n");
eval { deliver() };
like $@, qr/journal shorter than cursor/, 'reject checkpoint beyond last commit';
ParcelDesk::Relay::publish("$root/cursor", "1\n2\n");
eval { deliver() };
like $@, qr/trailing cursor data/, 'reject corrupt checkpoint';
is client()->request(GET($path))->content, "delivered\n", 'restored generation';
done_testing;
