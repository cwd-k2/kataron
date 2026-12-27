use v5.36;
use Test::More;
use Plack::Test;
use Plack::Request;
use Plack::Middleware::Lint;
use Plack::Util ();
use HTTP::Request::Common qw(GET HEAD POST DELETE);

# Exercise the actual .psgi loader and the inherited middleware wrapper.
# No server, port or shared database is needed.
sub client () {
    my $app = Plack::Util::load_psgi('example/parcel/app.psgi');
    return Plack::Test->create(Plack::Middleware::Lint->wrap($app));
}

my $desk = client();
my $path = '/parcels/PK-21';
sub expect ($request, $code, $body) {
    my $name = $request->method . ' ' . $request->uri;
    my $response = $desk->request($request);
    is $response->code, $code, "$name status";
    is $response->content, length($body) ? "$body\n" : '', "$name body";
    is $response->header('Cache-Control'), 'no-store', "$name no stale state";
    is $response->content_type, 'text/plain', "$name media type";
    return $response;
}

expect(GET($path), 404, 'parcel not found');
expect(POST("$path/dispatch"), 404, 'parcel not found');
expect(POST($path), 201, 'registered');
expect(POST($path), 409, 'already registered');
expect(POST("$path/deliver"), 409, 'invalid transition');
expect(GET("$path?ignored=yes"), 200, 'registered');
expect(HEAD($path), 200, '');
is expect(DELETE($path), 405, 'method not allowed')->header('Allow'), 'GET, HEAD, POST';
is expect(GET("$path/dispatch"), 405, 'method not allowed')->header('Allow'), 'POST';
expect(POST("$path/dispatch"), 200, 'dispatched');
expect(POST("$path/dispatch"), 409, 'invalid transition');
expect(GET($path), 200, 'dispatched');
expect(POST("$path/deliver"), 200, 'delivered');
expect(POST("$path/deliver"), 409, 'invalid transition');
expect(POST("$path/bypass"), 404, 'unknown route');
expect(POST('/parcels/bad'), 404, 'unknown route');
expect(POST('/parcels/' . ('X' x 33)), 404, 'unknown route');
expect(POST('/parcels/B'), 201, 'registered');
expect(GET($path), 200, 'delivered');
is client()->request(GET($path))->code, 404, 'each application owns its ledger';

# Test the contract assumptions at the same library version used in the trial.
my $headers = [];
is Plack::Util::header_push($headers, 'X-Parcel', 'A'), 2;
ok Plack::Util::header_exists($headers, 'x-parcel');
ok !Plack::Util::header_exists($headers, 'missing');
is Plack::Util::class_to_file('Parcel::Desk'), 'Parcel/Desk.pm';
my $env = GET('http://localhost/parcels/PK-21?trace=on')->to_psgi;
my $request = Plack::Request->new($env);
for my $pair (
    [address => 'REMOTE_ADDR'], [remote_host => 'REMOTE_HOST'],
    [protocol => 'SERVER_PROTOCOL'], [port => 'SERVER_PORT'],
    [user => 'REMOTE_USER'], [request_uri => 'REQUEST_URI'],
    [scheme => 'psgi.url_scheme'], [content_length => 'CONTENT_LENGTH'],
    [content_type => 'CONTENT_TYPE'],
) {
    my ($reader, $key) = @$pair;
    is $request->$reader(), $env->{$key}, "request $reader reads $key";
}
ok !$request->secure, 'http request';
$env->{'psgi.url_scheme'} = 'https';
ok $request->secure, 'request observes updated scheme';
my $view = Plack::Util::headers($headers);
$view->push('X-Relay', 'forwarded');
ok $view->exists('x-relay'), 'captured header list receives forwarded arguments';
is $view->get('X-Relay'), 'forwarded', 'forwarded header value';
done_testing;
