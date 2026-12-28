use v5.40;

sub checked_divide($n, $d) {
    die "zero divisor\n" if $d == 0;
    return $n / $d;
}

for my $d (2, 0) {
    try {
        say checked_divide(84, $d);
    } catch ($error) {
        say 'skipped';
    }
}
