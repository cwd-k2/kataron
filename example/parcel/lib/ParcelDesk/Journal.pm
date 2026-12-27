package ParcelDesk::Journal;
use v5.36;
use ParcelDesk ();

sub route {
    my ($line) = @_;
    die "invalid journal entry\n" unless $line =~ m{\A(/parcels/[A-Z0-9-]{1,32}(?:/(?:dispatch|deliver))?)\n\z};
    return $1;
}

# Only successful POST paths enter the log. Replay applies exactly the same
# transition checks as a live request, including duplicate registrations.
sub restore {
    my ($path, $ledger) = @_;
    return '' unless -e $path;
    open my $in, '<:raw', $path or die "cannot read journal: $!\n";
    my $history = '';
    local $! = 0;
    while (my $line = <$in>) {
        my $route = route($line);
        my $response = ParcelDesk::handle($ledger, {
            REQUEST_METHOD => 'POST', PATH_INFO => $route, SCRIPT_NAME => '', QUERY_STRING => '',
        });
        die "inconsistent journal\n" unless $response->[0] == 200 || $response->[0] == 201;
        $history .= $line;
        $! = 0;
    }
    die "journal read failed: $!\n" if $!;
    close($in) or die "journal close failed: $!\n";
    return $history;
}

sub empty_ledger { return {} }

# The caller holds a separate lock across read, validation and publication.
sub publish {
    my ($path, $bytes) = @_;
    open my $out, '>:raw', "$path.new" or die "cannot stage snapshot: $!\n";
    print {$out} $bytes or die "cannot write snapshot: $!\n";
    close($out) or die "cannot flush snapshot: $!\n";
    rename("$path.new", $path) or die "cannot commit snapshot: $!\n";
}

sub transact {
    my ($dir, $env) = @_;
    open my $lock, '>>', "$dir/lock" or die "cannot open lock: $!\n";
    flock($lock, 2) or die "cannot lock journal: $!\n";
    my $ledger = empty_ledger();
    my $path = "$dir/events";
    my $history = restore($path, $ledger);
    my $response = ParcelDesk::handle($ledger, $env);
    if ($env->{REQUEST_METHOD} eq 'POST' && ($response->[0] == 200 || $response->[0] == 201)) {
        publish($path, $history . $env->{PATH_INFO} . "\n");
    }
    return $response;
}

1;
