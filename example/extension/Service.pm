package Service;
use v5.40;
use Mouse;
use Local::Objects;
use Typist::Adapter qw(mouse_isa);
use NetworkTypes qw(Port);

has port => (is => 'ro', isa => mouse_isa('Port'), required => 1);
1;
