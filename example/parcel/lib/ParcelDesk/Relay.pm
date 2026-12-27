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

sub publish {
    my ($path, $bytes) = @_;
    open my $out, '>:raw', "$path.new" or die "cannot stage snapshot: $!\n";
    print {$out} $bytes or die "cannot write snapshot: $!\n";
    close($out) or die "cannot flush snapshot: $!\n";
    rename("$path.new", $path) or die "cannot commit snapshot: $!\n";
}

# No read or write transaction spans a network operation.
sub deliver {
    my ($dir, $url) = @_;
    open my $lock, '>>', "$dir/relay.lock" or die "cannot open relay lock: $!\n";
    flock($lock, 2) or die "cannot lock relay: $!\n";
    my $checkpoint = "$dir/cursor";
    my $done = cursor($checkpoint);
    my $db = ParcelDesk::Journal::database($dir);
    my $end = ParcelDesk::Journal::latest($db);
    die "journal shorter than cursor\n" if $end < $done;
    my $http = HTTP::Tiny->new(timeout => 5, max_redirect => 0);
    for my $number ($done + 1 .. $end) {
        my $line = ParcelDesk::Journal::event($db, $number);
        my $result = $http->post($url, +{
            content => $line,
            headers => +{ 'content-type' => 'text/plain', 'idempotency-key' => "parcel-$number" },
        });
        die "delivery failed at event $number: $result->{status}\n" unless $result->{success};
        publish($checkpoint, "$number\n");
    }
    return $end - $done;
}

1;
