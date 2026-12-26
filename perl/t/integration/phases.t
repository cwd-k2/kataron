use v5.40;
use Test::More;

sub observe (@args) {
    open my $child, '-|', $^X, '-It/fixtures/phases', @args, 't/fixtures/phases/order.pl' or die $!;
    chomp(my @events=<$child>);
    close $child or die "phase probe failed: $?";
    return \@events;
}
my @compile = (
    'main.begin START', 'module.begin START', 'module.unit START',
    'module.import START', 'main.after START', 'main.unit START',
    'last.check CHECK', 'module.check CHECK', 'first.check CHECK',
);
is_deeply observe('-c'), \@compile, 'syntax check sees all initial units in reverse CHECK order';
is_deeply observe(), [@compile, 'first.init INIT', 'module.init INIT',
    'last.init INIT', 'main.run RUN', 'eval.begin RUN', 'eval.unit RUN', 'main.end END'],
    'run starts after INIT and nested compilation does not reopen CHECK';
done_testing;
