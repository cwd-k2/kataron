use v5.40;
use Time::HiRes qw(clock_gettime CLOCK_PROCESS_CPUTIME_ID);
use Kataron -runtime;

newtype Id = Int;
sub positive :T(Int -> Bool) ($x) { $x > 0 }
sub width :T(Str -> Int) ($s) { return length $s }
sub twice :T(Int -> Num) ($x) { $x * 2 }

my $n = 500_000;
my ($first, $second) = (Id(41), Id(42));
my ($i, $j) = (41, 42);
my $sink = 0;
my $id = Id(0);
my @cases = (
    ['plain copy', sub { for (1..$n) { $sink = $i; $sink = $j } }, 2],
    ['ID copy',    sub { for (1..$n) { $id = $first; $id = $second } }, 2],
    ['positive',   sub { $sink = positive(42) for 1..$n }, 1],
    ['width',      sub { $sink = width('answer') for 1..$n }, 1],
    ['twice',      sub { $sink = twice(21) for 1..$n }, 1],
);
say "Kataron $Kataron::VERSION, ", Kataron::Magic::elision(\&positive) // 'checked', ', CPU ns/op';
for my $case (@cases) {
    my ($name, $run, $ops) = @$case;
    my @times;
    for (0..7) {
        my $start = clock_gettime(CLOCK_PROCESS_CPUTIME_ID);
        $run->();
        push @times, (clock_gettime(CLOCK_PROCESS_CPUTIME_ID) - $start) * 1e9 / $n / $ops if $_;
    }
    die "wrong result for $name" unless $name eq 'ID copy' ? Id::unwrap($id) == 42
        : $name eq 'positive' ? $sink : $name eq 'width' ? $sink == 6 : $sink == 42;
    printf "%-12s %8.1f\n", $name, (sort { $a <=> $b } @times)[3];
}
