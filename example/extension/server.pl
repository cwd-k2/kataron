use v5.40;
use Typist -check, -runtime;
use NetworkTypes qw(Port SystemPort MaybePort);

BEGIN {
    assert_subtype 'SystemPort' => 'Num';
    assert_subtype 'Port' => 'MaybePort';
}

sub listen_port :Sig(MaybePort -> Port) ($port) {
    $port // Port(8080)
}

say listen_port(SystemPort(443));
say listen_port(undef);
