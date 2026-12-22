use v5.40;
use Time::HiRes qw(clock_gettime CLOCK_PROCESS_CPUTIME_ID);
use Config;
use Kataron -runtime;

newtype UserId = Int;
sub plain ($x) { $x + 1 }
sub checked :T(Int -> Int) ($x) { $x + 1 }
sub identity :T(UserId -> UserId) ($x) { $x }
sub generic :T(a -> a) ($x) { $x }
sub choose :T(a, a -> a) ($x,$y) { return $x if defined $x; $y }
sub select_id :T(Bool, a, a -> a) ($f,$x,$y) { $f ? $x : $y }
sub early :T(Int -> Int) ($x) { return $x+1 if $x; 0 }
sub read_record :T({values: [Int]} -> Int) ($r) { $r->{values}[0] }
sub read_list :T([a] -> a) ($xs) { return $xs->[0] }

my $n = shift // 100_000;
die "positive iterations required" unless $n =~ /\A[1-9][0-9]*\z/;
my $id = UserId(41);
my $native = defined &Kataron::Magic::native && Kataron::Magic::native(\&checked);
say "Perl $^V ($Config{archname}), Kataron $Kataron::VERSION, ",
    ($native ? 'native' : 'wrapper'), ", $n iterations, median of 7, CPU ns/op";
my $sink;
my $values = [41,42,43];
my $record = {values => $values};
my @cases = (
    ['plain',       sub { $sink = plain(41) for 1..$n }, 42],
    ['Int call',    sub { $sink = checked(41) for 1..$n }, 42],
    ['generic',     sub { $sink = generic(41) for 1..$n }, 41],
    ['generic choose',sub { $sink = choose(41,42) for 1..$n }, 41],
    ['ternary',      sub { $sink = select_id(!!0,41,42) for 1..$n }, 42],
    ['early return', sub { $sink = early(41) for 1..$n }, 42],
    ['record',       sub { $sink = read_record($record) for 1..$n }, 41],
    ['generic list', sub { $sink = read_list($values) for 1..$n }, 41],
    ['ID copy',     sub { $sink = $id for 1..$n }, 41, 1],
    ['ID unwrap',    sub { $sink = UserId::unwrap($id) for 1..$n }, 41],
    ['ID call',     sub { $sink = identity($id) for 1..$n }, 41, 1],
    ['ID roundtrip',sub { $sink = UserId::unwrap(UserId(41)) for 1..$n }, 41],
);
for my $case (@cases) {
    my ($label, $run, $want, $tagged) = @$case;
    my @samples;
    for (0..7) {
        my $start = clock_gettime(CLOCK_PROCESS_CPUTIME_ID);
        $run->();
        my $ns = (clock_gettime(CLOCK_PROCESS_CPUTIME_ID) - $start) * 1e9 / $n;
        die "wrong result: $label" unless ($tagged ? UserId::unwrap($sink) : $sink) == $want;
        push @samples, $ns if $_;
    }
    printf "%-15s %10.1f\n", $label, (sort { $a <=> $b } @samples)[3];
}
