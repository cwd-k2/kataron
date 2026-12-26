use v5.40;
use Kataron;

sub identity(): Str { (caller 0)[3] // 'none' }
sub origin(): Str { __FILE__ }
sub location(): Int { __LINE__ }
sub same(): Int { __SUB__ == \&same ? 1 : 0 }
sub fallback(): Int {
    my $s = 'a';
    $s =~ s/a/b/;
    return __SUB__ == \&fallback ? 1 : 0;
}
sub recursive($n: Int): Num {
    return 1 unless $n;
    __SUB__->($n - 1) + 1
}
sub caller_name { (caller 1)[3] // 'none' }
sub delegating(): Str { caller_name() }
sub inner {
    say !defined(wantarray) ? 'V' : wantarray ? 'L' : 'S';
    42
}
sub dispatch($early: Int): Int {
    return inner() if $early;
    inner()
}
sub counter(): Int { state $n = 0; ++$n }
sub scoped(): Int {
    my $cb = sub { return 'inner' };
    my $v = eval { return $cb->() };
    length $v
}
say identity();
say origin();
say location();
say same();
say fallback();
say recursive(3);
say delegating();
for (0,1) {
    dispatch($_);
    say scalar dispatch($_);
    say dispatch($_);
}
say scalar counter();
say counter();
say scoped();
sub nested_counter(): Int {
    do { state $value = 0; ++$value }
}
say scalar nested_counter();
say nested_counter();
sub sorted(): Str {
    my @numbers = sort { return $a <=> $b } (2,1);
    join ',', @numbers
}
say sorted();
use List::Util qw(first);
sub selected(): Str {
    my @values = (1, 2);
    my $picked = first { $_ = 'changed'; return 1 } @values;
    return "$picked/@values";
}
say selected();
