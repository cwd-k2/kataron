use v5.40;
use Kataron;
use NetworkTypes qw(Port);
use Endpoint;
use Service;

my $https: Port = 443;
my $alt: Port = 8443;
my $endpoint = Endpoint->new(port => $https);
$endpoint->port($alt);
my $service = Service->new(port => $endpoint->port);
say $service->port;
