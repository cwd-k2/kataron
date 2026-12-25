use Kataron;
use JSON::PP qw(encode_json);
use Orders;

sub reply($status: Str, $body: Str) {
    print "Status: $status\r\nContent-Type: application/json\r\nCache-Control: no-store\r\n\r\n";
    say $body;
    exit;
}

my $method = $ENV{REQUEST_METHOD} // '';
my $query = $ENV{QUERY_STRING} // '';
my $dir = $ENV{CHECKOUT_DIR} // '';
my $id = '';
my $sku = '';
my $qty = 0;

if ($method eq 'POST') {
    my $size = $ENV{CONTENT_LENGTH} // '';
    my $type = $ENV{CONTENT_TYPE} // '';
    unless ($type eq 'application/x-www-form-urlencoded' && $size =~ /\A[1-9][0-9]?\z/ && $query eq '') {
        reply('400 Bad Request', '{"error":"invalid_request"}');
    }
    my $bytes = int($size);
    my $body = '';
    while (length($body) < $bytes) {
        my $part = '';
        my $n = read(STDIN, $part, $bytes - length($body)) // 0;
        reply('400 Bad Request', '{"error":"short_body"}') unless $n;
        $body .= $part;
    }
    unless ($body =~ /\Aid=([a-zA-Z0-9_-]{8,64})&sku=([A-Z]{1,12})&qty=([1-9][0-9]?)\z/) {
        reply('400 Bad Request', '{"error":"invalid_order"}');
    }
    $id = $1;
    $sku = $2;
    $qty = int($3);
} elsif ($method eq 'GET') {
    unless ($query =~ /\Aid=([a-zA-Z0-9_-]{8,64})\z/) {
        reply('400 Bad Request', '{"error":"invalid_key"}');
    }
    $id = $1;
} else {
    reply('405 Method Not Allowed', '{"error":"method"}');
}
reply('503 Service Unavailable', '{"error":"storage"}') unless length($dir);
my $receipt = eval { Orders::request($dir, $id, $sku, $qty, $method eq 'POST') };
unless (defined $receipt) {
    reply('503 Service Unavailable', '{"error":"storage"}');
}
my $status = $receipt->{status};
reply('404 Not Found', '{"error":"not_found"}') if $status eq 'missing';
reply('409 Conflict', '{"error":"insufficient_stock"}') if $status eq 'stock';
reply('409 Conflict', '{"error":"id_reused"}') if $status eq 'conflict';
reply('201 Created', encode_json($receipt)) if $status eq 'created';
reply('200 OK', encode_json($receipt));
