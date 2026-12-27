use strict;
use warnings;
use Plack::Request;
use Plack::Util ();
use Plack::Middleware::Head;
use Plack::Middleware::ContentLength;

my $request = Plack::Request->new(+{
    REQUEST_METHOD => 'GET', PATH_INFO => '/search', SCRIPT_NAME => '',
    QUERY_STRING => 'tag=red&tag=blue', HTTP_ACCEPT => 'text/plain',
});
my $path = $request->path;
my $method = $request->method;
my $accept = $request->header('Accept');
my $query = $request->query_parameters;
my $last = $query->get('tag');
my $latest = $query->{tag};
my $absent = $query->{absent};
my @present = values %$query;
die unless defined $latest && $latest eq $last && !defined $absent
    && @present == 1 && $present[0] eq $latest;
my @tags = $query->get_all('tag');
my $missing = $query->get('missing');
my $fields = $query->as_hashref_multi;
my $text = Plack::Util::encode_html(join(',', @tags));
my $response = $request->new_response(200, ['Content-Type', 'text/plain'], $text);
my $headers = $response->headers;
$headers->push_header('X-Tag', 'red');
$headers->push_header('X-Tag', 'blue');
my $joined = $response->header('X-Tag');
my @values = $headers->header('X-Tag');
my $status = $response->status;
my $app = Plack::Middleware::Head->wrap(Plack::Middleware::ContentLength->wrap($response->to_app));
my $reply = $app->(+{REQUEST_METHOD => 'GET', SCRIPT_NAME => '', PATH_INFO => '/', QUERY_STRING => ''});
my $head = $app->(+{REQUEST_METHOD => 'HEAD', SCRIPT_NAME => '', PATH_INFO => '/', QUERY_STRING => ''});
die if @{$head->[2]};
my $length = Plack::Util::header_get($head->[1], 'Content-Length');
die unless defined $length && $length eq '8';
my $first = Plack::Util::header_get($reply->[1], 'X-Tag');
my @all = Plack::Util::header_get($reply->[1], 'X-Tag');
Plack::Util::header_set($reply->[1], 'X-Tag', 'merged');
my $merged = Plack::Util::header_get($reply->[1], 'X-Tag');
Plack::Util::header_remove($reply->[1], 'X-Tag');
my $removed = Plack::Util::header_get($reply->[1], 'X-Tag');
die if defined $missing || defined $removed;
print "$method $path $accept $last $joined $status $first $merged ", $reply->[2][0], "\n";
