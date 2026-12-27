use v5.36;
use File::Temp;
use Time::HiRes qw(clock_gettime CLOCK_MONOTONIC);
use ParcelDesk::Journal ();

# Use the same transaction entry point with either generation of the app.
my $dir = File::Temp->newdir;
sub request ($method, $number, $expected) {
    my $response = ParcelDesk::Journal::transact("$dir", +{
        REQUEST_METHOD => $method, PATH_INFO => "/parcels/X$number",
        QUERY_STRING => '', SCRIPT_NAME => '',
    });
    die "unexpected response to $method X$number" if $response->[0] != $expected
        || $response->[2][0] ne "registered\n";
}
sub now () { clock_gettime(CLOCK_MONOTONIC) }
for my $number (1..1000) {
    request('POST', $number, 201);
    next unless $number == 100 || $number == 1000;
    my @reads;
    for (1..50) {
        my $start = now();
        request('GET', 1, 200);
        push @reads, 1000 * (now() - $start);
    }
    @reads = sort { $a <=> $b } @reads;
    printf "%d events, GET median %.3f ms, p95 %.3f ms\n", $number, $reads[24], $reads[47];
}
