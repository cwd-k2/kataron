use v5.40;
use Test::More;
use Kataron -runtime;
use Kataron::Rules qw(instance rules_json);
use JSON::PP qw(decode_json);

instance Printable(Int);
instance Printable([a]) where Printable(a);
instance Pair(a, b) where Printable(a), Printable(b);

sub twice :T(a -> Num where a <: Num) ($n) { $n + $n }
is twice(4), 8, 'signature including a bound';
my $m = decode_json(rules_json());
is scalar @{$m->{rules}}, 6, 'conditional rules introduce demand for each premise';
my ($r) = grep { $_->{name} =~ /^instance .*Printable\(\[/ } @{$m->{rules}};
is_deeply $r->{body}, [[want => $r->{head}], [Printable => '?a']], 'a request alone cannot prove an instance';
eval q{BEGIN { instance Printable(Bad); } 1};
is $@, '', 'late registration leaves the initial theory unchanged';
for my $bad ('Printable(a) where Printable(b)', 'Printable(X)', 'Printable()', 'printable(Int)') {
    my $status = system {$^X} $^X, '-Ilib', '-Iblib/arch', '-MKataron::Rules=add_instance', '-e',
        'BEGIN { eval { add_instance($ARGV[0]) }; exit($@ ? 0 : 1) }', $bad;
    is $status, 0, "reject $bad";
}
done_testing;
