use v5.36;
use Plack::Test::Suite;
use HTTP::Message::PSGI;
use HTTP::Request::Common qw(GET POST);
use Test::More;

my %handlers = map { $_->[0] => $_->[2] } @Plack::Test::Suite::TEST;
for my $case (
    ['request->input seekable', POST('http://localhost/', Content => 'body'), 'body'],
    ['request->content on GET', GET('http://localhost/'), 'OK'],
) {
    my ($name, $request, $body) = @$case;
    my $response = $handlers{$name}->($request->to_psgi);
    is_deeply $response, [200, ['Content-Type', 'text/plain'], [$body]], $name;
}
done_testing;
