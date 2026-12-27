use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

plan skip_all => 'requires compiler' unless -x $checker;

# All forms of substitution require the same fallback, including an implicit
# target. Keep argument and result checks active on both execution paths.
my $source = <<'SRC';
use Kataron qw(:runtime);
sub replace($s: Str): Str { my $t = $s; OPERATION; $t }
sub bad_result($s: Str): Int { my $t = $s; OPERATION; $t }
say replace("abc");
eval { replace([]) };
die "unchecked argument" unless $@ =~ /argument .*expected Str/;
eval { my $got = bad_result("abc") };
die "unchecked result" unless $@ =~ /return expected Int/;
SRC
for my $op ('$t =~ s/a/b/', '$t =~s/a/b/', '$t =~  s{a}{b}', "\$t =~\ns/a/b/",
            'local $_ = $t; s/a/b/; $t = $_') {
    runs $source =~ s/OPERATION/$op/gr, "bbc\n", "checked substitution: $op";
}
if ($magic) {
    runs <<'SRC', "1,1,1,0\n", 'only executable operations in this sub influence native dispatch';
use Kataron qw(:runtime);
sub comment($x: Int): Int {
    # goto finish; try { defer {...} } =~ s/a/b/
    $x + 1
}
sub literal(): Str { "goto finish; try { defer {...} } =~ s/a/b/" }
sub outer($x: Int): Int { my $f = sub { s/a/b/ }; $x }
sub jump($x: Int): Int { goto
    DONE; DONE: $x }
say join ',', map { Kataron::Magic::native($_) ? 1 : 0 } (\&comment, \&literal, \&outer, \&jump);
SRC
}
runs <<'SRC', "1,-1,1\n", 'defer and try keep checked result handling across newlines';
use v5.40;
use feature 'defer';
no warnings 'experimental::defer';
use Kataron qw(:runtime);
sub later($v: Int): Int {
    defer
    { my $x = 1 }
    return $v;
}
sub attempt($v: Int): Int { try
    { die 'bad' unless $v } catch ($e) { return -1 }
    return $v
}
say join ',', later(1), attempt(0), attempt(1);
SRC

runs <<'SRC', "ok\n", 'Any accepts any single value but preserves list arity on both paths';
use Kataron qw(:runtime);
sub direct($n: Int): Any { return (1,2) if $n; return () }
sub wrapped($n: Int): Any { my $s = ""; $s =~s/a/b/; return (1,2) if $n; return () }
for my $call (\&direct, \&wrapped) {
    for my $n (0,1) {
        eval { my @values = $call->($n) };
        die "unchecked arity" unless $@ =~ /one result/;
    }
    die "wrong scalar" unless scalar($call->(1)) == 2;
    $call->(1);
}
say 'ok';
SRC
done_testing;
