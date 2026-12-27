use lib 't/lib';
use KataronTest::Native qw(--runtime-only);
use v5.40;
use Test::More;
use Config;
use Scalar::Util qw(dualvar);
use Kataron;

package UserId {
    def __PACKAGE__: Type;
}
BEGIN { Kataron::Runtime::scalar_variant('main::UserId', 'Int') }
package ProductId {
    def __PACKAGE__: Type;
}
BEGIN { Kataron::Runtime::scalar_variant('main::ProductId', 'Int') }
package Label {
    def __PACKAGE__: Type;
}
BEGIN { Kataron::Runtime::scalar_variant('main::Label', 'Str') }
package Boxed {
    def __PACKAGE__: Type { value: ArrayRef<Int> }
    sub unwrap($self): ArrayRef<Int> { $self->{value} }
}
sub Boxed($v: ArrayRef<Int>): Boxed { bless +{value => $v}, 'Boxed' }
package Item {
    def __PACKAGE__: Type { value: UserId }
    sub value($self): UserId { $self->{value} }
}
sub Item($v: UserId): Item { bless +{value => $v}, 'Item' }
sub roundtrip($id: UserId): UserId { $id }
sub number($n: Int): Int { $n }
sub generic<a: Type>($arg: a): a { $arg }
sub mismatch<a: Type>($arg: a): a { ProductId(1) }
sub wrap($id: UserId): UserId { return $id }
sub changed($id: UserId): UserId { $id + 1 }
my $is_id = sub ($v) { (Kataron::Magic::_brand($v) // '') eq 'main::UserId' };
my $id = UserId(42);
package Local::Source {
    sub TIESCALAR { bless +{reads => 0}, shift }
    sub FETCH { ++$_[0]{reads} == 1 ? main::UserId(42) : main::ProductId(42) }
}
tie my $external, 'Local::Source';
is UserId::unwrap($external), 42, 'extract the checked tied value';
is tied($external)->{reads}, 1, 'extractor reads the source once';
my $dual = UserId::unwrap(UserId(dualvar(42, 'answer')));
is "$dual", 'answer';
is 0+$dual, 42;
my $taint = q{
    use v5.40;
    use Scalar::Util qw(tainted);
    use Kataron::Runtime;
    BEGIN { Kataron::Runtime::scalar_variant('main::Token','Int') }
    my $id = Token(0 + $ARGV[0]);
    die unless tainted(Token::unwrap($id));
};
is system($^X, '-T', '-Iblib/lib', '-Iblib/arch', '-e', $taint, '42'), 0,
    'integer extraction retains taint';

my $label = Label("x\0\x{1F309}");
is ref($id), '', 'ordinary scalar';
is ref($label), '';
is Label::unwrap($label), "x\0\x{1F309}";
my $labels = +{ x => $label };
is Label::unwrap($labels->{x}), "x\0\x{1F309}", 'hash preserves a UTF-8 brand';
my $edited = $label;
substr($edited, 0, 1) = 'Z';
eval { Label::unwrap($edited) };
like $@, qr/expected named/, 'substring mutation invalidates the brand';
is Label::unwrap($label), "x\0\x{1F309}", 'other copies are independent';
is_deeply match(Boxed([1,2]), Boxed => sub ($v) { $v->unwrap }), [1,2], 'aggregate representation';
ok Kataron::Magic::native(\&roundtrip);
ok Kataron::Magic::native(\&wrap);
for my $raw (-42, 0, ~0, '007', dualvar(7, '007')) {
    my $original = UserId($raw);
    my $duplicate = $original;
    is UserId::unwrap($duplicate), $raw, 'copy preserves scalar representation';
    ++$duplicate;
    ok !$is_id->($duplicate), 'mutating a copy invalidates only its brand';
    is UserId::unwrap($original), $raw, 'source unchanged';
}
my $copy = $id;
my @a = ($id);
my %h = (id=>$id);
my $row = Item($id);
my $field = match($row, Item=>sub ($x) { $x->value });
for my $x ($copy, $a[0], $h{id}, $field, roundtrip($id), wrap($id), generic($id)) {
    is UserId::unwrap($x), 42, 'copy carries the brand';
}
ok $is_id->($id), 'unwrap leaves the input tagged';
ok !$is_id->($_), 'no brand inherited'
    for 42, ProductId(42), UserId::unwrap($id), $id+0, $id+1, "$id", $id.'x';
eval { UserId('oops') };
like $@, qr/expected Int/;
eval { UserId::unwrap(ProductId(42)) };
like $@, qr/expected named/;
eval { roundtrip(42) };
like $@, qr/argument 1 expected named/;
eval { wrap(ProductId(1)) };
like $@, qr/argument 1 expected named/;
eval { number($id) };
like $@, qr/expected Int/;
eval { my $x = mismatch($id) };
like $@, qr/return expected var/;
eval { my $x = changed($id) };
like $@, qr/return expected named/;
$copy = 42;
ok !$is_id->($copy), 'plain overwrite with equal payload';
$copy = $id;
++$copy;
ok !$is_id->($copy), 'in-place mutation';
--$copy;
ok !$is_id->($copy), 'restoring the number cannot restore its brand';
is UserId::unwrap(UserId($copy)),42;
$copy = $id;
undef $copy;
ok !$is_id->($copy);
my $slot: UserId = $id;
eval { $slot = ProductId(42) };
like $@, qr/assignment/;
is UserId::unwrap(roundtrip($slot)),42, 'typed slot preserves old value';
for (1..1000) {
    $copy = UserId($_);
    die unless UserId::unwrap($copy) == $_;
    $copy = 17;
    die if $is_id->($copy);
}
pass('reused slots do not leak tags');
SKIP: {
    skip 'ithreads unavailable', 1 unless $Config{useithreads};
    require threads;
    is threads->create(sub { UserId::unwrap(roundtrip($id)) })->join(), 42, 'thread clone';
}
done_testing;
