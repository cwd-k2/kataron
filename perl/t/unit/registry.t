use v5.40;
use Test::More;
use Kataron::Runtime::Registry;
use Kataron::Runtime::Plans ();
use Kataron::Runtime::Attributes ();
use Kataron::Runtime::Descriptor qw(native_type);

my ($first,$second) = map { Kataron::Runtime::Registry->new } 1..2;
my $bound = 1;
my $cv = sub { $bound };
$first->register_name($cv, 'A::f');
$first->register_name($cv, 'A::f');
is_deeply [$first->names], ['A::f'];
is_deeply [$second->names], [], 'registries do not share state';
undef $cv;
is_deeply [$first->names], [], 'released CV also releases its name';
{
    my $unique = 17;
    my $handler = sub { $unique };
    $first->remember_constructor('A', $handler);
    $first->remember_hook('A', $handler, 1);
    ok $first->owns('A', $handler);
    is native_type(['variant','A',{},0], 0, $first), '#A';
    ok !defined $second->constructor('A');
}
ok !defined $first->constructor('A'), 'registry does not keep the CV alive';
ok ! $first->installed('A', undef), 'expired hooks are not installed';

Kataron::Runtime::Attributes::install('Local::Owner');
ok Kataron::Runtime::Attributes::owns_scalar_hook('Local::Owner');
my $code = \&Local::Owner::MODIFY_CODE_ATTRIBUTES;
{
    no warnings 'redefine';
    *Local::Owner::MODIFY_SCALAR_ATTRIBUTES = sub { 'delegated' };
}
ok !Kataron::Runtime::Attributes::owns_scalar_hook('Local::Owner');
Kataron::Runtime::Attributes::install('Local::Owner');
Kataron::Runtime::Attributes::install('Local::Owner');
is \&Local::Owner::MODIFY_CODE_ATTRIBUTES, $code, 'unaffected hook stays installed';
is_deeply [Local::Owner::MODIFY_SCALAR_ATTRIBUTES('Local::Owner', \my $v, 'Other')], ['delegated'];
ok !Kataron::Runtime::Attributes::owns_scalar_hook('Local::Owner'), 'chained hook cannot authorize elision';

eval q{ BEGIN { Kataron::Runtime::Plans::plan('12_3'); die "aborted" } };
like $@, qr/aborted/;
eval q{ BEGIN { Kataron::Runtime::Plans::plan('12_3'); Kataron::Runtime::Plans::plan('12_3') } };
like $@, qr/duplicate CV plan/;
eval q{ BEGIN { Kataron::Runtime::Plans::attach(sub {}, '12_3') } };
like $@, qr/missing CV plan/, 'failed compilation releases its pending plan';
done_testing;
