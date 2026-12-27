use v5.36;
use Plack::Request;
use Plack::Response;
use DBI;

# The connection belongs to the app. Only the request's statement handle
# and parameter values live for a single invocation.
sub stock {
    my ($database, $env) = @_;
    my $request = Plack::Request->new($env);
    my $response = Plack::Response->new(400, ['Content-Type', 'text/plain'], 'missing sku');
    my $sku = $request->query_parameters->get('sku');
    return $response->finalize unless defined $sku && length $sku;
    my $query = $database->prepare('SELECT units FROM stock WHERE sku = ?') // die "prepare";
    $query->execute($sku) // die "execute";
    my $row = $query->fetchrow_arrayref;
    die "read failed" if $query->err;
    if (defined $row) {
        my $units = $row->[0];
        $response->status(200);
        $response->body(defined $units ? "$units" : 'pending');
    } else {
        $response->status(404);
        $response->body('unknown sku');
    }
    return $response->finalize;
}

sub build_stock {
    my $database = DBI->connect('dbi:SQLite:dbname=:memory:', '', '', +{
        RaiseError => 1, PrintError => 0, AutoCommit => 1,
    }) // die "connect";
    $database->do('CREATE TABLE stock (sku TEXT PRIMARY KEY, units INTEGER)');
    $database->do('INSERT INTO stock VALUES (?, ?), (?, ?), (?, ?)', undef, 'MUG', 8, 'PEN', undef, 'BAG', 0);
    return sub { stock($database, shift) };
}

build_stock();
