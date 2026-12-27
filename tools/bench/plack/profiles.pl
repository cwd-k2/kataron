use v5.36;
use Test::More;
use DBI;
use HTTP::Message::PSGI;
use HTTP::Tiny;
use Test::TCP;
use HTTP::Server::PSGI;
use HTTP::Request::Common qw(GET POST);
use Plack::Middleware::Lint;
use Plack::Request;
use Plack::Test;
use Plack::Util ();
use Kataron::Dev::IO qw(capture);

is capture($^X, '-I' . $ARGV[0], 'tests/fixtures/ext/web.pl'),
    "GET /search text/plain blue red, blue 200 red merged red,blue\n", 'repeated query parameters and headers';
is capture($^X, 'tests/fixtures/ext/transactions.pl'),
    "1 1 0E0 8 PEN\n", 'true zero, SQL NULL, end of data and rollback';

my $env = POST('http://localhost/upload', Content_Type => 'form-data', Content => [
    tag => 'one', tag => 'two',
    file => [undef, 'report.txt', Content_Type => 'text/plain', Content => 'abc'],
])->to_psgi;
my $request = Plack::Request->new($env);
is scalar $request->param('tag'), 'two', 'scalar value';
is_deeply [$request->param('tag')], [qw(one two)], 'ordered values';
is_deeply [$request->param('missing')], [], 'missing list';
is scalar $request->param('missing'), undef, 'missing scalar';
eval { $request->parameters->get_one('tag') };
like $@, qr/Multiple values/, 'get_one rejects multiple values';
my $file = $request->uploads->get('file');
isa_ok $file, 'Plack::Request::Upload';
is $file->basename, 'report.txt', 'upload name';
is $file->size, 3, 'upload length';
is scalar $file->content_type, 'text/plain', 'upload MIME type';
is_deeply [sort $request->param()], ['tag'], 'no argument lists parameter names';
is_deeply [$request->upload()], ['file'], 'no argument lists upload names';
is scalar $request->upload('file'), $file, 'upload scalar';
is $request->uploads->{'file'}, $file, 'hash read returns the same upload';
is $request->uploads->{'other'}, undef, 'absent upload';
is_deeply [values %{$request->uploads}], [$file], 'present upload values';
is_deeply [$request->upload('file')], [$file], 'upload list';

for my $raise (0, 1) {
    my $db = DBI->connect('dbi:SQLite:dbname=:memory:', '', '', +{ RaiseError => $raise, PrintError => 0 });
    my $ok = eval { $db->prepare('SELECT * FROM nonexistent') };
    my $error = $@;
    is $ok, undef, 'no invalid statement handle';
    is !!$error, !!$raise, 'RaiseError controls the exception';
    ok defined $db->errstr, 'driver reports a diagnostic';
    $db->disconnect;
}

my $app = Plack::Util::load_psgi('tests/fixtures/ext/stock.psgi');
my $client = Plack::Test->create(Plack::Middleware::Lint->wrap($app));
for my $case (
    ['', 400, 'missing sku'], ['?sku=', 400, 'missing sku'],
    ['?sku=MUG', 200, '8'], ['?sku=PEN', 200, 'pending'],
    ['?sku=MUG&sku=BAG', 200, '0'], ['?sku=UNKNOWN', 404, 'unknown sku'],
    ['?sku=MUG%27', 404, 'unknown sku'],
) {
    my ($query, $code, $content) = @$case;
    my $reply = $client->request(GET("/$query"));
    is_deeply [$reply->code, $reply->content], [$code, $content], "stock lookup $query";
}
# Verify the transport profile over loopback. The preceding redirect
# carries its own status and headers, and the final 204 has no body.
delete local @ENV{qw(http_proxy https_proxy all_proxy HTTP_PROXY HTTPS_PROXY ALL_PROXY)};
local $ENV{no_proxy} = '127.0.0.1,localhost';
my $server = Test::TCP->new(code => sub ($port) {
    HTTP::Server::PSGI->new(host => '127.0.0.1', port => $port)->run(sub ($env) {
        return [302, ['Location', '/empty'], []] if $env->{PATH_INFO} eq '/start';
        return [204, [], []];
    });
});
my $url = 'http://127.0.0.1:' . $server->port;
my $http = HTTP::Tiny->new(timeout => 5);
my $result = $http->get("$url/start");
is $result->{status}, 204, 'final status';
is $result->{redirects}[0]{status}, 302, 'prior status';
is $result->{redirects}[0]{headers}{location}, '/empty', 'prior headers';
ok !defined $result->{content}, 'no entity on 204';
ok !defined $http->head("$url/empty")->{content}, 'no entity on HEAD';
done_testing;
