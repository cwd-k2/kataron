use v5.40;
use Test::More;
use JSON::PP qw(decode_json);
use Kataron::Rules qw(add_fact add_rule add_goal rules_json);

BEGIN {
    my $v = [node => 'a'];
    add_fact 'x', $v;
    $v->[1] = 'changed';
}
UNITCHECK {
    add_rule 'seen', [seen => '?x'], [node => '?x'];
    add_goal [seen => 'a'];
}
my $late_error;
CHECK {
    eval { add_fact 'in CHECK', ['changed'] };
    $late_error = $@;
}
like $late_error, qr/ended before CHECK/, 'CHECK cannot add assumptions';
my $data = decode_json(rules_json());
is $data->{version}, 2;
is_deeply $data->{goals}, [['seen', 'a']], 'unit conclusions visible to the project';
is_deeply $data->{rules}[1]{head}, ['node','a'], 'terms copied on registration';
is add_fact('late', ['changed']), 0, 'runtime registration is inactive';
ok eval(q{ BEGIN { Kataron::Rules::add_fact('eval', ['changed']) } 1 }), 'late unit can load';
is_deeply decode_json(rules_json()), $data, 'late BEGIN cannot change the snapshot';
eval q{ use Kataron -check; 1 };
like $@, qr/initial compilation/, 'a late -check cannot silently miss CHECK';
done_testing;
