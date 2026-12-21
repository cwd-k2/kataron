use v5.40;
use Test::More;
use Typist -runtime;
use Typist::Rules qw(instance rules_json);
use JSON::PP qw(decode_json);

BEGIN {
    instance 'Printable(Int)';
    instance '<A> Printable([A]) where Printable(A)';
    instance '<A, B> Pair(A, B) where Printable(A), Printable(B)';
}

sub twice :T(<A> A -> Num where A <: Num) ($n) { $n + $n }
is twice(4), 8, 'signature including a bound';
my $m = decode_json(rules_json());
is scalar @{$m->{rules}}, 6, 'conditional rules introduce demand for each premise';
my ($r) = grep { $_->{name} =~ /^instance .*Printable\(\[/ } @{$m->{rules}};
is_deeply $r->{body}, [[want => $r->{head}], [Printable => '?A']], 'a request alone cannot prove an instance';
for my $bad ('<A, B> Printable(A) where Printable(B)', 'Printable(X)', 'Printable()', 'printable(Int)') {
    eval "BEGIN { instance '$bad' } 1";
    # A late compilation is inert, even for an invalid provider.
    is $@, '', 'runtime code cannot register instances';
}
for my $bad ('<A, B> Printable(A) where Printable(B)', 'Printable(X)', 'Printable()', 'printable(Int)') {
    my $status = system {$^X} $^X, '-Ilib', '-MTypist::Rules=instance', '-e',
        'BEGIN { eval { instance($ARGV[0]) }; exit($@ ? 0 : 1) }', $bad;
    is $status, 0, "reject $bad";
}
ok !Typist::Rules->can('type_rule') && !Typist::Rules->can('call_rule');
ok !__PACKAGE__->can('assert_subtype');
done_testing;
