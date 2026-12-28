use v5.40;

my $first = +{ state => 'ready' };
my $second = +{ state => 'queued' };
my $cursor = $first;
for (1 .. 2) {
    $cursor->{state} = 1;
    $cursor = $second;
}
my $after_loop = $second->{state};
say $after_loop;

my $job = +{ worker => $first };
eval {
    $job->{worker} = $second;
    die "retry\n";
};
# eval catches the exception. It does not undo the reference assignment.
$job->{worker}{state} = 'retry';
my $after_error = $second->{state};
say $after_error;
