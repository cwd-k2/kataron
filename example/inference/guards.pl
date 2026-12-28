use v5.40;
use Scalar::Util qw(looks_like_number refaddr);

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
my $text = '41';
if (looks_like_number $text && $text > 0) {
    say $text + 1;
}
say 'same' if refaddr $scores == refaddr $alias;
