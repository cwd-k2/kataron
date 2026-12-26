use Kataron qw(:check :runtime);
use Scalar::Util qw(dualvar);
sub exact($n: Int): Int { return $n }
sub width($s: Str): Int { length $s }
sub forward($n: Int): Int { exact($n) }
sub first<a: Type>($x: a, $y: a): a { $x }
sub accept_values($xs: ArrayRef<Int>): Int { 1 }
sub scaled($n: Int): Num {
    my $x: Num = $n;
    $x = $x * 3;
    return $x
}
say join ',', exact(42), width('tea'), forward(7), first('a','b'), scaled(2);
# Dynamic callers exercise the runtime without defeating static checking
# of the declarations under test.
eval q{
    say scalar exact(dualvar(42, 'answer'));
    say join ',', exact('12'), exact(-2);
    for my $bad (sub { exact(dualvar(2.5,'2')) }, sub { exact('Inf') },
                 sub { first(1,'x') }, sub { accept_values([1,'bad']) }) {
        eval { $bad->() };
        die "missed invalid argument" unless $@ =~ /argument .*expected/;
        say 'rejected';
    }
    say first(1,2);
};
die $@ if $@;
