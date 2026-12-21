use v5.40;
use Test::More;
use JSON::PP qw(decode_json);
use Kataron::Rules qw(fact rule goal rules_json);

BEGIN {
    my $v = [node => 'a'];
    fact 'x', $v;
    $v->[1] = 'changed';
}
UNITCHECK {
    rule 'seen', [seen => '?x'], [node => '?x'];
    goal [seen => 'a'];
}
my $late_error;
CHECK {
    eval { fact 'in CHECK', ['changed'] };
    $late_error = $@;
}
like $late_error, qr/ended before CHECK/, 'CHECK cannot add assumptions';
my $data = decode_json(rules_json());
is $data->{version}, 2;
is_deeply $data->{goals}, [['seen', 'a']], 'unit conclusions visible to the project';
is_deeply $data->{rules}[1]{head}, ['node','a'], 'terms copied on registration';
is fact('late', ['changed']), 0, 'runtime registration is inactive';
ok eval(q{ BEGIN { Kataron::Rules::fact('eval', ['changed']) } 1 }), 'late unit can load';
is_deeply decode_json(rules_json()), $data, 'late BEGIN cannot change the snapshot';
eval q{ use Kataron -check; 1 };
like $@, qr/initial compilation/, 'a late -check cannot silently miss CHECK';
done_testing;
