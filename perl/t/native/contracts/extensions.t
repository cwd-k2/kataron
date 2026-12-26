use lib 't/lib';
use KataronTest::Native qw(--runtime-only --root ../example/extension);
use v5.40;
use Test::More;
use Kataron;
use NetworkTypes qw(Port SystemPort MaybePort);
sub checked_port($p: Port): Port { $p }
sub system_port($p: SystemPort): SystemPort { $p }
sub optional_port($p: MaybePort): MaybePort { $p }
is checked_port(65535), 65535, 'upper bound';
is system_port(443), 443, 'nested refinement';
for my $n (0, -1, 65536, 'no') {
    eval { checked_port($n) };
    like $@, qr/expected/, "reject invalid port $n";
}
for my $n (0, 1024) {
    eval { system_port($n) };
    like $@, qr/expected/, "check both predicates for $n";
}
is optional_port(undef), undef;
is optional_port(1), 1;
eval { optional_port(0) };
like $@,qr/expected/;
ok !exists $INC{'Moo.pm'} && !exists $INC{'Mouse.pm'}, 'frameworks remain optional';
def Safe: Type = Int { $_ = 99; 1 };
sub safe($x: Safe): Int { $x }
is safe(3), 3, 'predicate cannot replace the returned scalar';
done_testing;
