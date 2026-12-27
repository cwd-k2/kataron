package ParcelDesk::Feed;
use v5.36;
use ParcelDesk ();
use ParcelDesk::Journal ();

# The immutable prefix ends before the first response callback.
sub stream {
    my ($dir) = @_;
    return sub {
        my $respond = shift;
        my $db = ParcelDesk::Journal::database($dir);
        my $end = ParcelDesk::Journal::latest($db);
        my $writer = $respond->([200, ['Content-Type', 'text/plain', 'Cache-Control', 'no-store']]);
        for my $number (1 .. $end) {
            my $line = ParcelDesk::Journal::event($db, $number);
            $writer->write($line);
        }
        $writer->close();
    };
}

sub download {
    my ($dir) = @_;
    my $in = ParcelDesk::Journal::snapshot($dir);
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
        my $history = '';
        if ($method eq 'GET') {
            return download($dir) if $archive;
            return stream($dir) if $env->{'psgi.streaming'};
            my $db = ParcelDesk::Journal::database($dir);
            my $end = ParcelDesk::Journal::latest($db);
            for my $number (1 .. $end) {
                $history .= ParcelDesk::Journal::event($db, $number);
            }
        }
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
