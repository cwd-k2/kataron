use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

{
    require JSON::PP;
    local $checker = 'must-not-run';
    open my $sample, '<', '../example/checkout/quote.pl' or die $!;
    my $src = do { local $/; <$sample> };
    for my $case (
        ['sku=MUG&qty=2', 200, +{subtotal=>3600, shipping=>600, total=>4200}],
        ['sku=MUG&qty=3', 200, +{subtotal=>5400, shipping=>0, total=>5400}],
        ['sku=MUG&qty=8', 200, +{subtotal=>14400, shipping=>0, total=>14400}],
        ['sku=MUG&qty=9', 409, +{error=>'insufficient_stock'}],
        ['sku=CUP&qty=1', 404, +{error=>'unknown_sku'}],
        ['sku=MUG&qty=0', 400, +{error=>'invalid_query'}],
        ['sku=MUG&qty=2&price=0', 400, +{error=>'invalid_query'}],
    ) {
        my ($query,$code,$body) = @$case;
        local $ENV{QUERY_STRING} = $query;
        my ($exit,$response,$err) = @{invoke($src, [], '', '-I../example/checkout/lib')};
        is_deeply [$exit,$err], [0,''], "checkout $query";
        my ($headers,$json) = split /\r\n\r\n/, $response, 2;
        like $headers, qr/^Status: $code [^\r\n]+\r\nContent-Type: application\/json\z/, "status $code";
        is_deeply JSON::PP::decode_json($json), $body, "response $query";
    }
}
{
    local $checker = 'must-not-run';
    open my $sample, '<', '../example/checkout/receipt.pl' or die $!;
    my $src = do { local $/; <$sample> };
    is_deeply invoke($src, [], '', '-I../example/checkout/lib'),
        [0,"MUG x 2: 3600 + 600 = 4200 JPY\nTracking: pending\n",''],
        'receipt uses the quote and falls back when tracking is absent';
}
done_testing;
