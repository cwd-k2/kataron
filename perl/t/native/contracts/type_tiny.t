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
use Kataron::Adapter::TypeTiny qw(kataron_type mouse_type);
use Types::Standard qw(Int Bool);
use Type::Params qw(compile);
use LineItem;

for my $name (qw(Int Num Str Bool Undef)) {
    subtest $name => sub {
        my $type = kataron_type($name);
        my $validate = compile($type);
        my $mouse = mouse_type($type);
        for my $v (undef, true, false, 0, 1, -4, 0.25, '001', '1e2', '+12', 'abc', [], {}) {
            my $ok = !!Kataron::Boundary->matches([$name], $v, {});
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
ok !Int->check('1e2') && kataron_type('Int')->check('1e2'), 'different input languages';
ok Bool->check(undef) && !kataron_type('Bool')->check(undef), 'no boolean alias';

{
    package Test::Basket;
    use Mouse;
    use Types::Standard qw(Int);
    use Kataron::Adapter::TypeTiny qw(mouse_type kataron_type);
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
for my $bad ({}, {sku => 'MUG', quantity => -1}, {sku => 'MUG', quantity => 'x'},
    {sku => 'MUG', quantity => 1, tags => [[]]}) {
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
