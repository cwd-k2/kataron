use v5.40;
use Test::More;
use lib 'example/extension';
use Kataron -runtime;
use NetworkTypes qw(Port SystemPort MaybePort);
use Kataron::Adapter qw(predicate);

sub checked_port :T(Port -> Port) ($p) { $p }
is Port(65535), 65535, 'upper bound';
is SystemPort(443), 443, 'unboxed nested refinement';
for my $n (0, -1, 65536, 'no') {
    eval { Port($n) };
    like $@, qr/NetworkTypes::Port/, "reject invalid port $n";
}
for my $n (0, 1024) {
    eval { SystemPort($n) };
    like $@, qr/SystemPort/, "check both predicates for $n";
}
eval { checked_port(0) };
like $@, qr/expected NetworkTypes::Port/, 'check a runtime argument';
my $valid = predicate('MaybePort');
ok $valid->(undef);
ok $valid->(1);
ok !$valid->(0);
ok !exists $INC{'Moo.pm'} && !exists $INC{'Mouse.pm'}, 'frameworks remain optional';
eval { NetworkTypes->import('Port') };
like $@, qr/duplicate/;
eval { NetworkTypes->import('Missing') };
like $@, qr/no type/;
BEGIN {
    refine Safe => 'Int', sub { $_[0] = 99; 1 };
}
is Safe(3), 3, 'predicate cannot replace the returned scalar';
done_testing;
