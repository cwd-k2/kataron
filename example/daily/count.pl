use Kataron;

my %freq: Hash<Int> = ();
for my $word (qw(red blue red)) {
    $freq{$word}++;
}
for my $key (sort keys %freq) {
    my $count: Int = $freq{$key};
    say "$key $count";
}
