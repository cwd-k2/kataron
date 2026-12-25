use strict;
use warnings;

my %freq;
for my $word (qw(red blue red)) {
    $freq{$word}++;
}
for my $key (sort keys %freq) {
    my $count = $freq{$key};
    print "$key $count\n";
}
