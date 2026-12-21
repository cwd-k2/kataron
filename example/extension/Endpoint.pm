package Endpoint;
use v5.40;
use Moo;
use Local::Objects;
use Typist::Adapter qw(moo_isa);
use NetworkTypes qw(Port);

has port => (is => 'rw', isa => moo_isa('Port'), required => 1);
1;
