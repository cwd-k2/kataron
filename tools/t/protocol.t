use v5.36;
use utf8;
use Test::More;
use Kataron::Dev::LSP;
use Kataron::Dev::Docs;
sub parse ($input) {
    open my $fh, '<', \$input or die $!;
    return Kataron::Dev::LSP::receive(+{reader=>$fh});
}
is_deeply parse("content-length: 2\r\n\r\n{}"), +{}, 'case insensitive header';
for my $input ("\r\n", "Content-Length: 3\r\n\r\n{}", "Content-Length: 2\r\nContent-Length: 2\r\n\r\n{}") {
    eval { parse($input) };
    ok $@, 'reject invalid transport';
}
my $html = Kataron::Dev::Docs::highlight("📦 <Int>\n# 注文\n", ['type','comment'], [0,4,3,0,0,1,0,4,1,0]);
like $html, qr{📦 &lt;<span class="kt">Int</span>&gt;\n<span class="c"># 注文</span>}, 'UTF-16 positions and escaped markup';
done_testing;
