package ParcelDesk::Feed;
use v5.36;
use ParcelDesk ();
use ParcelDesk::Journal ();

# Opening a snapshot before starting the response keeps a concurrent
# rename from splicing two generations into one HTTP response.
sub stream {
    my ($path) = @_;
    return sub {
        my $respond = shift;
        open my $in, '<:raw', $path or die "cannot open feed: $!\n";
        my $writer = $respond->([200, ['Content-Type', 'text/plain', 'Cache-Control', 'no-store']]);
        local $! = 0;
        while (my $line = <$in>) {
            $writer->write($line);
            $! = 0;
        }
        die "feed read failed: $!\n" if $!;
        close($in) or die "feed close failed: $!\n";
        $writer->close();
    };
}

sub download {
    my ($path) = @_;
    open my $in, '<:raw', $path or die "cannot open archive: $!\n";
    return [200, ['Content-Type', 'text/plain', 'Cache-Control', 'no-store'], $in];
}

sub serve {
    my ($dir, $env) = @_;
    my $method = $env->{REQUEST_METHOD};
    my $archive = $env->{PATH_INFO} eq '/archive';
    if ($archive || $env->{PATH_INFO} eq '/events') {
        if ($method ne 'GET' && $method ne 'HEAD') {
            my $res = ParcelDesk::reply(405, 'method not allowed');
            push @{$res->[1]}, 'Allow', 'GET, HEAD';
            return $res;
        }
        my $path = "$dir/events";
        if ($method eq 'GET' && -f $path) {
            return download($path) if $archive;
            return stream($path) if $env->{'psgi.streaming'};
        }
        my $history = $method eq 'HEAD' ? '' : ParcelDesk::Journal::restore($path, {});
        return [200, ['Content-Type', 'text/plain', 'Cache-Control', 'no-store'], [$history]];
    }
    my $response = ParcelDesk::Journal::transact($dir, $env);
    @{$response->[2]} = () if $method eq 'HEAD';
    return $response;
}

sub build {
    my ($dir) = @_;
    return sub { serve($dir, shift) };
}

1;
