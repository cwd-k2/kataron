use v5.40;
use Kataron -check, -runtime;
use NetworkTypes qw(Port SystemPort MaybePort);

BEGIN {
    prove 'SystemPort <: Num';
    prove 'Port <: MaybePort';
}

sub listen_port :T(MaybePort -> Port) ($port) {
    $port // Port(8080)
}

say listen_port(SystemPort(443));
say listen_port(undef);
