use v5.40;
use Test::More;
use File::Temp qw(tempdir);
use IPC::Open3;
use JSON::PP qw(decode_json);
use Symbol qw(gensym);

my $dir = tempdir(CLEANUP => 1);
my $file = "$dir/orders.tsv";
sub ledger ($data) {
    open my $f, '>', $file or die $!;
    print {$f} $data;
    close $f or die $!;
}
sub start ($method, $query, $body = '', $len = length($body)) {
    local %ENV = (%ENV, REQUEST_METHOD => $method, QUERY_STRING => $query,
        CONTENT_LENGTH => $len, CONTENT_TYPE => 'application/x-www-form-urlencoded',
        CHECKOUT_DIR => $dir);
    my $err = gensym;
    my $pid = open3(my $in, my $out, $err, $^X, '-Mblib',
                    '-I../example/checkout/lib', '../example/checkout/orders.pl');
    print {$in} $body;
    close $in;
    return [$pid, $out, $err];
}
sub finish ($child) {
    my ($pid,$out,$err) = @$child;
    local $/;
    my $text = <$out>;
    my $warnings = <$err>;
    waitpid $pid,0;
    is_deeply [$?, $warnings], [0,''], 'clean CGI exit' or diag $text;
    my ($status,$json) = $text =~ /\AStatus: (\d+) [^\r]+\r\nContent-Type: application\/json\r\nCache-Control: no-store\r\n\r\n(.*)\n\z/;
    return [$status,decode_json($json)];
}
sub request (@args) { finish(start(@args)) }

my $order = 'id=order001&sku=MUG&qty=2';
ledger('');
is_deeply request('POST','',$order),[201,{status=>'created',id=>'order001',qty=>2,sku=>'MUG',total=>4200}], 'authoritative price plus delivery';
my $read = request('GET','id=order001');
is $read->[1]{total},4200,'new process reads saved order';
is_deeply request('POST','',$order),$read,'idempotent retry';
is request('POST','','id=order001&sku=MUG&qty=1')->[0],409,'key collision';
is request('POST','',"$order&price=1")->[0],400,'reject price injection';
is request('POST','',$order,80)->[0],400,'truncated input';
is request('POST','','id=order002&sku=MUG&qty=0')->[0],400,'zero quantity';
is request('POST','','id=order002&sku=UNLISTED&qty=1')->[0],404,'unknown SKU';
is request('GET','id=order002')->[0],404,'no order for rejected requests';
is request('DELETE','id=order001')->[0],405,'unsupported method';
my @jobs = map { start('POST','',"id=order00$_&sku=MUG&qty=6") } 2..5;
my @results = map { finish($_) } @jobs;
is_deeply [sort map { $_->[0] } @results],[201,409,409,409],'only one process can buy the last six';
my ($winner) = grep { $_->[0] == 201 } @results;
is $winner->[1]{total},10800,'free delivery';
is request('GET',"id=$winner->[1]{id}")->[1]{total},10800,'committed receipt survives restart';
ledger("broken\n");
is request('POST','',$order)->[0],503,'fail closed on corrupt history';
ledger('');
mkdir "$file.tmp" or die $!;
is request('POST','',$order)->[0],503,'staging failure';
is -s $file,0,'failed commit does not consume stock';
done_testing;
