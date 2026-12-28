use v5.40;

my $scores = +{ blue => 7, red => undef };
my $alias = $scores;
if (exists $scores->{red} && !defined $scores->{red}) {
    say 'pending';
}
$alias->{red} = 9;
if (defined $scores->{red}) {
    say $scores->{red} + $scores->{blue};
}
# The last successful stat supplies the cached file test.
if (stat('.') && -d _) {
    say 'directory';
}
