package ParcelDesk::Relay;
use v5.36;
use HTTP::Tiny;
use ParcelDesk::Journal ();

sub cursor {
    my ($path) = @_;
    return 0 unless -e $path;
    open my $in, '<:raw', $path or die "cannot read cursor: $!\n";
    my $value = <$in> // die "missing cursor\n";
    die "bad cursor\n" unless $value =~ /\A(0|[1-9][0-9]{0,14})\n\z/;
    my $position = int($1);
    die "trailing cursor data\n" if defined <$in>;
    close($in) or die "cannot close cursor: $!\n";
    return $position;
}

# Never hold the application lock over a network operation. The open file
# refers to a complete immutable generation even if new events arrive.
sub deliver {
    my ($dir, $url) = @_;
    open my $lock, '>>', "$dir/relay.lock" or die "cannot open relay lock: $!\n";
    flock($lock, 2) or die "cannot lock relay: $!\n";
    my $checkpoint = "$dir/cursor";
    my $done = cursor($checkpoint);
    return 0 if !$done && !-e "$dir/events";
    open my $in, '<:raw', "$dir/events" or die "cannot open events: $!\n";
    my $http = HTTP::Tiny->new(timeout => 5, max_redirect => 0);
    my $number = 0;
    local $! = 0;
    while (my $line = <$in>) {
        $number++;
        ParcelDesk::Journal::route($line);
        if ($number > $done) {
            my $result = $http->post($url, {
                content => $line,
                headers => { 'content-type' => 'text/plain', 'idempotency-key' => "parcel-$number" },
            });
            die "delivery failed at event $number: $result->{status}\n" unless $result->{success};
            ParcelDesk::Journal::publish($checkpoint, "$number\n");
        }
        $! = 0;
    }
    die "event read failed: $!\n" if $!;
    close($in) or die "cannot close events: $!\n";
    die "journal shorter than cursor\n" if $number < $done;
    return $number - $done;
}

1;
