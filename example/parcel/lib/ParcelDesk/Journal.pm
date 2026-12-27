package ParcelDesk::Journal;
use v5.36;
use DBI;
use ParcelDesk ();

sub empty_ledger { return +{} }

# Caller holds the write transaction for POST, including during import.
sub request {
    my ($db, $method, $path) = @_;
    my $parts = ParcelDesk::route($path);
    return ParcelDesk::reply(404, 'unknown route') unless defined $parts;
    my $id = $parts->[0];
    my $ledger = empty_ledger();
    my $row = $db->selectrow_arrayref(
        'SELECT state FROM events WHERE parcel = ? ORDER BY seq DESC LIMIT 1', undef, $id);
    if (defined $row) {
        my $state = $row->[0] // die "missing state\n";
        $ledger->{$id} = "$state";
    }
    my $response = ParcelDesk::dispatch($ledger, $method, $id, $parts->[1]);
    if ($method eq 'POST' && ($response->[0] == 200 || $response->[0] == 201)) {
        my $state = $ledger->{$id} // die "missing transition\n";
        $db->do('INSERT INTO events(parcel, state, path) VALUES (?, ?, ?)', undef, $id, $state, $path);
    }
    return $response;
}

sub migrate {
    my ($db, $path) = @_;
    return unless -e $path;
    open my $in, '<:raw', $path or die "cannot read journal: $!\n";
    local $! = 0;
    while (my $line = <$in>) {
        die "incomplete journal entry\n" unless chomp $line;
        my $response = request($db, 'POST', $line);
        die "inconsistent journal\n" unless $response->[0] == 200 || $response->[0] == 201;
        $! = 0;
    }
    die "journal read failed: $!\n" if $!;
    close($in) or die "journal close failed: $!\n";
}

sub transaction {
    my ($db, $work) = @_;
    $db->begin_work();
    my $result = eval {
        my $value = $work->();
        $db->commit();
        +{ value => $value };
    };
    unless (defined $result) {
        my $error = "$@";
        $db->rollback();
        die $error;
    }
    return $result->{value};
}

sub database {
    my ($dir) = @_;
    die "invalid database directory\n" if $dir =~ /[;\0]/;
    my $db = DBI->connect("dbi:SQLite:dbname=$dir/parcel.sqlite", '', '', +{
        RaiseError => 1, PrintError => 0, AutoCommit => 1, sqlite_use_immediate_transaction => 1,
    }) // die "cannot open database\n";
    my $ready = "SELECT name FROM sqlite_master WHERE type='table' AND name='events'";
    return $db if $db->selectrow_arrayref($ready, undef);
    # A competing opener may finish migration while we wait for the writer.
    transaction($db, sub {
        unless ($db->selectrow_arrayref($ready, undef)) {
            $db->do("CREATE TABLE events (
                seq INTEGER PRIMARY KEY, parcel TEXT NOT NULL,
                state TEXT NOT NULL CHECK (state IN ('registered', 'dispatched', 'delivered')),
                path TEXT NOT NULL)", undef);
            $db->do('CREATE INDEX latest ON events(parcel, seq)', undef);
            migrate($db, "$dir/events");
        }
        return 1;
    });
    return $db;
}

sub transact {
    my ($dir, $env) = @_;
    my $db = database($dir);
    my $method = $env->{REQUEST_METHOD};
    my $path = $env->{PATH_INFO};
    return request($db, $method, $path) unless $method eq 'POST';
    return transaction($db, sub { request($db, $method, $path) });
}

sub snapshot {
    my ($dir) = @_;
    my $db = database($dir);
    my $rows = $db->prepare('SELECT path FROM events ORDER BY seq') // die "cannot prepare archive\n";
    $rows->execute();
    open my $out, '+>', undef or die "cannot stage archive: $!\n";
    while (my $row = $rows->fetchrow_arrayref()) {
        my $path = $row->[0] // die "missing path\n";
        print {$out} "$path\n" or die "cannot write archive: $!\n";
    }
    seek($out, 0, 0) or die "cannot rewind archive: $!\n";
    return $out;
}

sub latest {
    my ($db) = @_;
    my $row = $db->selectrow_arrayref('SELECT CAST(seq AS TEXT) FROM events ORDER BY seq DESC LIMIT 1', undef);
    return 0 unless defined $row;
    return int($row->[0] // die "missing sequence\n");
}

sub event {
    my ($db, $number) = @_;
    my $row = $db->selectrow_arrayref('SELECT path FROM events WHERE seq = ?', undef, $number)
        // die "missing event\n";
    my $path = $row->[0] // die "missing path\n";
    return "$path\n";
}

1;
