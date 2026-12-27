use v5.40;
use Time::HiRes qw(clock_gettime CLOCK_PROCESS_CPUTIME_ID);
use Kataron;

package Id {
    def __PACKAGE__: Type { value: Int }
    sub unwrap($self): Int { $self->{value} }
}
sub Id($v: Int): Id { bless +{value => $v}, 'Id' }
sub positive($x: Int): Bool { $x > 0 }
sub width($s: Str): Int { return length $s }
sub twice($x: Int): Num { $x * 2 }

sub local_plain($n: Int): Num { my $x = $n; $x = $x * 2; $x }
sub local_typed($n: Int): Num { my $x: Num = $n; $x = $x * 2; $x }

my $n = 500_000;
my $m = 20_000;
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
    ['plain local', sub { $sink = local_plain(21) for 1..$m }, 1, $m],
    ['typed local', sub { $sink = local_typed(21) for 1..$m }, 1, $m],
);
say "Kataron $Kataron::VERSION, ", Kataron::Magic::elision(\&positive) // 'checked', ', CPU ns/op';
say "typed local uses ", @{ Kataron::Magic::pads(\&local_typed) } ? 'native pad' : 'tie';
for my $case (@cases) {
    my ($name, $run, $ops, $count) = @$case;
    my @times;
    for (0..7) {
        my $start = clock_gettime(CLOCK_PROCESS_CPUTIME_ID);
        $run->();
        push @times, (clock_gettime(CLOCK_PROCESS_CPUTIME_ID) - $start) * 1e9 / ($count // $n) / ($ops // 1) if $_;
    }
    die "wrong result for $name" unless $name eq 'ID copy' ? Id::unwrap($id) == 42
        : $name eq 'positive' ? $sink : $name eq 'width' ? $sink == 6 : $sink == 42;
    printf "%-12s %8.1f\n", $name, (sort { $a <=> $b } @times)[3];
}
