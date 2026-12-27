use v5.40;
use Test::More;
use File::Temp qw(tempdir);
use lib 't/lib';
use KataronTest::Process;

my $tools = '../example/tools';
my $dir = tempdir(CLEANUP => 1);
local $ENV{KATARON_BIN} = "$dir/no-checker";

sub review ($data, @args) {
    KataronTest::Process::run($data, $^X, "$tools/review.pl", @args);
}
my $diff = "7\t3\tlib/new name.pm\n-\t-\tphoto.png\n0\t0\told => new\n3\t1\tlast";
my $report = "files=4 binary=1 added=10 removed=4 changed=14\nlargest=10\tlib/new name.pm\n";
is_deeply review($diff, 14), [0, $report, ''], 'exactly on budget, mixed input';
is_deeply review($diff, 13), [256, $report, ''], 'over budget retains the report';
is_deeply review('', 0), [0, "files=0 binary=0 added=0 removed=0 changed=0\n", ''], 'empty diff';
like review('', '-1')->[2], qr/usage/, 'invalid limit';
for my $bad ("-\t1\tbad", "1\t0\tname\0", "malformed") {
    my ($rc, $out, $error) = @{review("1\t0\tok\n$bad\n")};
    ok $rc && !length($out) && $error =~ /line 2/, 'reject broken input before publishing';
}

# Deliberately only a header. This tool checks dimensions, not pixel data or CRC.
sub png_prefix ($name, $bytes) {
    my $path = "$dir/$name.png";
    open my $out, '>:raw', $path or die $!;
    print {$out} $bytes or die $!;
    close $out or die $!;
    return $path;
}
sub png_budget (@args) {
    KataronTest::Process::run('', $^X, "$tools/png/budget.pl", @args);
}
my $sig = "\x89PNG\r\n\x1a\n";
my $prefix = pack 'a8Na4N2C5N', $sig, 13, 'IHDR', 30, 20, 8, 6, 0, 0, 0, 0;
my $image = png_prefix('with spaces', $prefix);
my $heading = "status\twidth\theight\tpixels\tpath\n";
is_deeply png_budget(600, $image), [0, $heading . "ok\t30\t20\t600\t$image\n", ''],
    'inclusive pixel budget';
is_deeply png_budget(599, $image), [256, $heading . "over\t30\t20\t600\t$image\n", ''],
    'excess pixels signal failure';
my @broken = ("$dir/missing.png");
my $output = $heading . "not-file\t-\t-\t-\t$broken[0]\n";
for my $n (0..32) {
    my $path = png_prefix("short$n", substr($prefix, 0, $n));
    push @broken, $path;
    $output .= "short\t-\t-\t-\t$path\n";
}
for my $case (
    ['signature', 0, 'X'], ['ihdr', 11, "\x00"], ['ihdr', 12, 'X'],
    ['dimensions', 19, "\0"], ['dimensions', 20, "\x80"],
    ['method', 28, "\x02"], ['color', 25, "\x05"], ['depth', 24, "\x04"],
) {
    my ($problem, $offset, $value) = @$case;
    my $bytes = $prefix;
    substr($bytes, $offset, 1) = $value;
    my $path = png_prefix("$problem$offset", $bytes);
    push @broken, $path;
    $output .= "$problem\t-\t-\t-\t$path\n";
}
is_deeply png_budget(600, @broken, $image), [256, $output . "ok\t30\t20\t600\t$image\n", ''],
    'every short prefix and malformed metadata rejected, next file still inspected';
like png_budget('1e6', $image)->[2], qr/usage/, 'reject non-decimal limit';

sub summarize ($data) {
    KataronTest::Process::run($data, $^X, "-I$tools/access/lib", "$tools/access/summary.pl");
}
my $header = "status\trequests\tknown_bytes\tmissing_sizes\n";
open my $in, '<', "$tools/access/sample.log" or die $!;
my $logs = do { local $/; <$in> };
close $in or die $!;
my $summary = $header . "200\t2\t512\t0\n503\t2\t12\t1\n";
is_deeply summarize($logs), [0, $summary, ''], 'zero bytes and missing sizes stay distinct';
is_deeply summarize("private data\n$logs"), [256, $summary, "rejected 1 of 5 log lines\n"],
    'mixed stream reports loss without echoing the bad record';
is_deeply summarize(qq{::1 - - [now] "GET /?secret=yes HTTP/1.1" 404 14\r\n}),
    [0, $header . "404\t1\t14\t0\n", ''], 'omit addresses and request targets';
SKIP: {
    eval { require Plack::Middleware::AccessLog; require Plack::Test; require Plack::Request; require HTTP::Request::Common; 1 }
        or skip 'optional live Plack access logs', 1;
    local @INC = ("../example/parcel/lib", @INC);
    require ParcelDesk;
    my $stream = '';
    for my $format (qw(common combined)) {
        my $app = Plack::Middleware::AccessLog->wrap(
            ParcelDesk::build(+{}),
            format => $format, logger => sub ($line) { $stream .= $line }
        );
        Plack::Test::test_psgi($app, sub ($request) {
            my $path = '/parcels/TEST';
            $request->(HTTP::Request::Common::GET($path, 'User-Agent' => 'Test "user"'));
            $request->(HTTP::Request::Common::POST($path));
            $request->(HTTP::Request::Common::POST($path));
            $request->(HTTP::Request::Common::POST("$path/dispatch"));
            $request->(HTTP::Request::Common::POST("$path/deliver"));
            $request->(HTTP::Request::Common::GET($path));
        });
    }
    my $expected = "200\t6\t62\t0\n201\t2\t22\t0\n404\t2\t34\t0\n409\t2\t38\t0\n";
    is_deeply summarize($stream), [0, $header . $expected, ''],
        'project live Parcel Desk common and combined responses without leaking request data';
}

my $reconcile = "$tools/reconcile";
sub compare_files ($a, $b) {
    KataronTest::Process::run('', $^X, '-Mblib', "$reconcile/check.pl", $a, $b);
}
sub compare_rows ($invoices, $payments) {
    for my ($name, $data) (i => $invoices, p => $payments) {
        open my $out, '>:raw', "$dir/$name" or die $!;
        print {$out} $data or die $!;
        close $out or die $!;
    }
    return compare_files("$dir/i", "$dir/p");
}
my $columns = "invoice\tissue\tdue\tpaid\tpaid_minus_due\n";
is_deeply compare_files("$reconcile/invoices.tsv", "$reconcile/payments.tsv"),
    [256, $columns . "A102\tshort\t810\t700\t-110\nA103\tover\t900\t930\t30\n"
        . "A104\tshort\t600\t0\t-600\nA105\tunknown\t-\t100\t-\n", ''],
    'sample reports four exceptions in invoice order';
is_deeply compare_rows("001\t7\r\n1\t5\n", "r1\t001\t4\nr2\t1\t5\nr3\t001\t3"),
    [0, $columns, ''], 'partial transfers, distinct padded IDs and final line without newline';
is_deeply compare_rows('', "p\t0\t1\nq\t0\t2\n"),
    [256, $columns . "0\tunknown\t-\t3\t-\n", ''], 'combine unassigned payments';
for my $case (
    ["a\t1\na\t2\n", '', qr/i:2: duplicate invoice/],
    ["a\t1\n", "p\ta\t1\np\tb\t2\n", qr/p:2: duplicate payment/],
    ['', "p\ta\t1\t\n", qr/p:1: expected payment/],
    ["=bad\t1", '', qr/i:1: invalid identifier/],
    ["a\t0", '', qr/i:1: expected a positive/],
    ["a\t2.3", '', qr/i:1: expected a positive/],
    ["a\t1000000000000", '', qr/i:1: expected a positive/],
    ['', "p\ta\t999999999999\nq\ta\t1\n", qr/p:2: total exceeds/],
) {
    my ($a, $b, $why) = @$case;
    my ($rc, $out, $error) = @{compare_rows($a, $b)};
    ok $rc && !length($out) && $error =~ $why, "atomic rejection $why" or diag $error;
}
done_testing;
