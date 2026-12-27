use lib 't/lib';
use KataronTest::Native qw(--runtime-only --root ../example/extension);
use v5.40;
use Test::More;
use NetworkTypes ();
use lib '../example/extension';

for my ($module, $class) (qw(Moo Endpoint Mouse Service)) {
    subtest $module => sub {
        my $path = "$module.pm";
        eval { require $path; 1 } or do {
            plan skip_all => "$module is optional" if !$ENV{KATARON_REQUIRE_FRAMEWORKS} && $@ =~ /^Can't locate \Q$path\E in/;
            die $@;
        };
        require "$class.pm";
        my $value = $class->new(port => 443);
        is $value->port, 443;
        for my $args (+{}, +{port => 65536}, +{port => 0}, +{port => 'no'}) {
            eval { $class->new(%$args) };
            ok $@, 'reject missing or invalid port';
        }
        eval { $value->port(0) };
        ok $@, 'invalid write rejected';
        is $value->port, 443;
        eval { $value->port(8080) };
        if ($module eq 'Moo') {
            is $@, '';
            is $value->port, 8080;
        } else {
            ok $@, 'read-only';
            is $value->port, 443;
        }
    };
}
done_testing;
