package Depot::Input::Carrier;
use v5.40;
use Kataron;

# The scanner sends a fixed, unquoted CSV dialect. Only known event
# codes map to transitions. Prefix IDs to isolate this feed from the CLI.
sub decode($row: Str): Str {
    die "invalid carrier row\n"
        unless $row =~ /\A([0-9]{1,12}),([A-Z]{2,8}),([A-Za-z0-9-]{1,32}),([A-Z]{2})\z/;
    my $seq = $1;
    my $code = $2;
    my $tracking = $3;
    my $event = $4;
    my $id = "scan-$code-$seq";
    return "$id SCAN $code $tracking out" if $event eq 'OD';
    return "$id SCAN $code $tracking delivered" if $event eq 'OK';
    return "$id SCAN $code $tracking retry" if $event eq 'NA';
    return "$id REFUSE $code $tracking" if $event eq 'RT';
    die "unknown carrier event: $event\n";
}

1;
