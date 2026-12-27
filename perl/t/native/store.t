use lib 't/lib';
use KataronTest::Native qw(--runtime-only);
use v5.40;
use Test::More;
use Config;
use Scalar::Util qw(dualvar);
use Kataron;

package Id {
    def __PACKAGE__: Type;
}
BEGIN { Kataron::Runtime::scalar_variant('main::Id', 'Int') }
package Other {
    def __PACKAGE__: Type;
}
BEGIN { Kataron::Runtime::scalar_variant('main::Other', 'Int') }
my ($slot, $a, $b) = (Id(0), Id(7), Id(-9));
sub put ($v) { $slot = $v; 1 }
sub switch_id($v: Id): Id { $slot = $v; $slot }
my $copy = sub { $slot = $a; $slot = $b; 1 };
my $alias = \$slot;
for (1..1000) {
    die unless Id::unwrap(switch_id($a)) == 7;
    $copy->();
    die unless Id::unwrap($$alias) == -9;
}
pass 'repeated stores in a closure and a contracted sub update the same slot';
is Id::unwrap($a), 7;
is Id::unwrap($b), -9;
++$slot;
--$slot;
is Kataron::Magic::_brand($slot), undef, 'the reused watcher still invalidates';
put($b);
is Id::unwrap($slot), -9, 'fresh assignment restores a valid identity';
put(Other(-9));
is Other::unwrap($slot), -9, 'same payload, different type';
put(-9);
is Kataron::Magic::_brand($slot), undef, 'untagged source';
put($a);
put(Id(dualvar(42, 'answer')));
is Id::unwrap($slot), 'answer', 'do not discard the string representation';
put(Id(~0));
is Id::unwrap($slot), ~0, 'unsigned integer';
put(undef);
ok !defined $slot;
put($a);
Internals::SvREADONLY($slot, 1);
eval { put($b) };
like $@, qr/read-only/;
Internals::SvREADONLY($slot, 0);
is Id::unwrap($slot), 7;
package Local::Watched {
    sub TIESCALAR { bless +{count => 0}, shift }
    sub STORE { ++$_[0]{count}; $_[0]{value} = $_[1] }
    sub FETCH { $_[0]{value} }
}
tie my $watched, 'Local::Watched';
sub write_tied { $watched = $a; $watched = $b; 1 }
write_tied();
is tied($watched)->{count}, 2;
is Id::unwrap($watched), -9;
SKIP: {
    skip 'ithreads unavailable', 1 unless $Config{useithreads};
    require threads;
    is threads->create(sub { $copy->(); Id::unwrap($slot) })->join(), -9, 'thread-local destination';
}
done_testing;
