use Kataron;
use JSON::PP qw(encode_json);
use Pricing;

sub respond($status: Str, $json: Str) {
    print "Status: $status\r\n";
    print "Content-Type: application/json\r\n\r\n";
    say $json;
    exit;
}

my $item = +{ sku => 'MUG', price => 1800, stock => 8 };
my $query = $ENV{QUERY_STRING} // '';
unless ($query =~ /\Asku=([A-Z]+)&qty=([1-9][0-9]?)\z/) {
    respond('400 Bad Request', '{"error":"invalid_query"}');
}
my $sku = $1;
my $qty = int($2);
if ($sku ne $item->{sku}) {
    respond('404 Not Found', '{"error":"unknown_sku"}');
}
if ($qty > $item->{stock}) {
    respond('409 Conflict', '{"error":"insufficient_stock"}');
}

my $quote = Pricing::quote($item, $qty);
respond('200 OK', encode_json($quote));
