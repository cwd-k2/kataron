use v5.40;
use Kataron;
use NetworkTypes qw(Port SystemPort MaybePort);

def numeric: IsSubtype<SystemPort, Num> = auto_prove();
def optional: IsSubtype<Port, MaybePort> = auto_prove();

sub listen_port[Pure]($port: MaybePort): Port {
    return $port if defined $port;
    return 8080;
}

my $https: SystemPort = 443;
say listen_port($https);
say listen_port(undef);
