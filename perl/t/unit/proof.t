use v5.40;
use Test::More;
use JSON::PP qw(encode_json);
use Kataron::Runtime::Proof::Response ();

my $cv = +{ file => '/app.pl', function => 'main::n', shape => 'Int Str : p0 length' };
my $pad = +{ name => '$x', start => 0, inferred => 'Int', declared => undef };
sub decode (@items) {
    Kataron::Runtime::Proof::Response::decode(encode_json(+{version => 2, functions => \@items}));
}
is_deeply decode(), [], 'empty batch';
my $record = +{ %$cv, pads => [$pad] };
is_deeply decode($record), [$record], 'inferred local with no declared type';
for my $bad (undef, [], +{}, +{%$cv, file => ''}, +{%$cv, shape => []}) {
    eval { decode($cv,$bad) };
    like $@, qr/malformed function proof/, 'invalid record after a valid one';
}
for my $bad ([], +{}, [undef], [+{%$pad, start => -1}], [+{%$pad, slot => 1}]) {
    eval { decode($cv,+{ %$cv, pads => $bad }) };
    like $@, qr/malformed pad proof/, 'invalid or untrusted pad identity';
}
eval { Kataron::Runtime::Proof::Response::decode('{"version":1,"functions":[]}') };
like $@, qr/invalid runtime proof response/, 'reject mismatched schema';
done_testing;
