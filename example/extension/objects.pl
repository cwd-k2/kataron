use v5.40;
use NetworkTypes qw(Port);
use Endpoint;
use Service;

my $endpoint = Endpoint->new(port => Port(443));
$endpoint->port(Port(8443));
my $service = Service->new(port => $endpoint->port);
say $service->port;
