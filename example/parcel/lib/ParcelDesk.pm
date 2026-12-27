package ParcelDesk;
use v5.36;
use Plack::Request;
use Plack::Util ();

sub reply {
    my ($status, $text) = @_;
    my $headers = ['Content-Type', 'text/plain; charset=utf-8'];
    Plack::Util::header_push($headers, 'Cache-Control', 'no-store');
    return [$status, $headers, ["$text\n"]];
}

sub handle {
    my ($ledger, $env) = @_;
    my $request = Plack::Request->new($env);
    my $parts = route($request->path);
    return reply(404, 'unknown route') unless defined $parts;
    return dispatch($ledger, $request->method, $parts->[0], $parts->[1]);
}

sub route {
    my ($path) = @_;
    return undef unless $path =~ m{\A/parcels/([A-Z0-9-]{1,32})(?:/(dispatch|deliver))?\z};
    return [$1, $2 // ''];
}

sub dispatch {
    my ($ledger, $method, $id, $action) = @_;
    my $state = $ledger->{$id};
    if (!length($action) && ($method eq 'GET' || $method eq 'HEAD')) {
        return reply(404, 'parcel not found') unless defined $state;
        return reply(200, $state);
    }
    if ($method ne 'POST') {
        my $error = reply(405, 'method not allowed');
        Plack::Util::header_push($error->[1], 'Allow', length $action ? 'POST' : 'GET, HEAD, POST');
        return $error;
    }
    if ($action eq '') {
        return reply(409, 'already registered') if defined $state;
        $ledger->{$id} = 'registered';
        return reply(201, 'registered');
    }
    return reply(404, 'parcel not found') unless defined $state;
    my $required = $action eq 'dispatch' ? 'registered' : 'dispatched';
    return reply(409, 'invalid transition') if $state ne $required;
    my $next = $action eq 'dispatch' ? 'dispatched' : 'delivered';
    $ledger->{$id} = $next;
    return reply(200, $next);
}

sub build {
    my ($ledger) = @_;
    return sub { handle($ledger, shift) };
}

1;
