use v5.40;
use Test::More;
use lib '../example/extension';

BEGIN {
    for my $file (qw(Type/Tiny.pm Types/Standard.pm Type/Params.pm Moo.pm Mouse.pm)) {
        eval { require $file; 1 } or do {
            plan skip_all => "$file is optional" if !$ENV{KATARON_REQUIRE_FRAMEWORKS} && $@ =~ /^Can't locate \Q$file\E in/;
            die $@;
        };
    }
}
use Kataron::Adapter::TypeTiny qw(kataron_type tiny_check);
use Kataron::Adapter::Mouse qw(mouse_type);
use Types::Standard qw(Int Bool ArrayRef Maybe);
use Type::Params qw(compile);
use LineItem;

for my $name (qw(Int Num Str Bool Undef)) {
    subtest $name => sub {
        my $type = kataron_type($name);
        my $validate = compile($type);
        my $mouse = mouse_type($type);
        for my $v (undef, true, false, 0, 1, -4, 0.25, '001', '1e2', '+12', 'abc', [], +{}) {
            my $ok = !!Kataron::Boundary->matches([$name], $v, +{});
            is !!$type->check($v), $ok, 'Type::Tiny';
            is !!$mouse->check($v), $ok, 'Mouse';
            is !!eval { $validate->($v); 1 }, $ok, 'Type::Params';
        }
    };
}
for my $invalid ('Void', 'Int | Str', 'UserType', []) {
    ok !eval { kataron_type($invalid); 1 }, 'no second signature parser';
}
ok !eval { mouse_type('Int'); 1 }, 'require a real constraint object';
{
    package Legacy::Adapter;
    use Kataron::Adapter::TypeTiny qw(mouse_type);
    sub wrap ($type) { mouse_type($type) }
}
my $old = Legacy::Adapter::wrap(Int);
ok $old->check(2) && !$old->check('1e2'), 'old mouse_type import still delegates the predicate';
my $coercing = Int->plus_coercions(Types::Standard::Str(), sub { 42 });
ok $coercing->has_coercion, 'source constraint has a coercion';
my $check_only = mouse_type($coercing);
ok !$check_only->has_coercion && !$check_only->check('bad'), 'Mouse adapter only transfers validation';
ok !eval { tiny_check('Int', 1); 1 }, 'no lookup by type name';
my $nested = ArrayRef[Maybe[Int]];
for my $value ([], [undef, '001'], [1, '1e2'], undef, +{}) {
    my $result = tiny_check($nested, $value);
    ok kataron_type('Bool')->check($result), 'predicate returns a Perl boolean';
    is $result, !!$nested->check($value), 'preserve nested checks';
}
my $custom = Int->where(sub { $_ % 2 == 0 });
ok tiny_check($custom, 4) && !tiny_check($custom, 3), 'project constraint';
my $broken = Int->where(sub { die "broken predicate\n" });
eval { tiny_check($broken, 1) };
like $@, qr/broken predicate/, 'do not disguise predicate failures as invalid input';
ok !Int->check('1e2') && kataron_type('Int')->check('1e2'), 'different input languages';
ok Bool->check(undef) && !kataron_type('Bool')->check(undef), 'no boolean alias';

{
    package Test::Basket;
    use Mouse;
    use Types::Standard qw(Int);
    use Kataron::Adapter::TypeTiny qw(kataron_type);
    use Kataron::Adapter::Mouse qw(mouse_type);
    has units => (is => 'rw', isa => mouse_type(Int), required => 1);
    has stock => (is => 'ro', isa => mouse_type(kataron_type('Int')), required => 1);
}
my $basket = Test::Basket->new(units => 1, stock => '1e2');
is $basket->stock, '1e2', 'validator does not coerce';
ok !eval { $basket->units('1e2'); 1 }, 'preserve the original validator';
is $basket->units, 1;

{
    package Test::Stock;
    use Moo;
    use Kataron::Adapter::TypeTiny qw(kataron_type);
    has units => (is => 'rw', isa => kataron_type('Int'), required => 1);
}
my $stock = Test::Stock->new(units => '1e2');
ok !eval { $stock->units('x'); 1 }, 'Kataron validator rejects Moo write';
is $stock->units, '1e2';

my $line = LineItem->new(sku => 'MUG', quantity => '003');
is $line->quantity, 3, 'coerced constructor';
is $line->quantity('005'), 5, 'coerced writer';
is $line->quantity, 5, 'reader';
is $line->discount, 0, 'default';
is $line->note, undef, 'optional';
is_deeply $line->tags, ['stock'], 'lazy builder';
for my $bad (+{}, +{sku => 'MUG', quantity => -1}, +{sku => 'MUG', quantity => 'x'},
    +{sku => 'MUG', quantity => 1, tags => [[]]}) {
    ok !eval { LineItem->new(%$bad); 1 }, 'invalid construction';
}
ok !eval { $line->quantity('no'); 1 }, 'failed coercion';
is $line->quantity, 5, 'no commit after rejection';
ok !eval { $line->sku('X'); 1 }, 'read only';
{
    package Test::Defaults;
    use Moo;
    use Types::Standard qw(Int);
    has first => (is => 'ro', isa => Int, default => sub { 'invalid' });
    has later => (is => 'ro', isa => Int, lazy => 1, builder => '_later');
    sub _later { 'invalid' }
}
ok !eval { Test::Defaults->new(); 1 }, 'eager default is checked at construction';
my $lazy = Test::Defaults->new(first => 1);
ok !eval { $lazy->later; 1 }, 'lazy builder is checked before the first successful read';
done_testing;
